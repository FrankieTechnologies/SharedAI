import html
import os
import re
import secrets
import sys
from pathlib import Path
from urllib.parse import quote

from fastapi import FastAPI, HTTPException, Query
from fastapi.responses import FileResponse, HTMLResponse, PlainTextResponse
import uvicorn

# Configuración de carpeta a compartir
if len(sys.argv) > 1:
    ROOT_DIR = Path(sys.argv[1]).resolve()
else:
    ROOT_DIR = Path(
        input("Arrastra o pega la ruta de la carpeta que quieres compartir y presiona Enter:\n> ")
        .strip()
        .strip('"')
    ).resolve()

if not ROOT_DIR.exists() or not ROOT_DIR.is_dir():
    print(f"Error: La carpeta '{ROOT_DIR}' no existe.")
    sys.exit(1)

# Modo solo lectura vs permitir descargas
if "ALLOW_DOWNLOADS" in os.environ:
    ALLOW_DOWNLOADS = os.environ["ALLOW_DOWNLOADS"].strip() in ("1", "true", "True", "s", "S")
else:
    ans = input("¿Permitir descargar archivos? (s = lectura + descargas / n = solo lectura): ").strip().lower()
    ALLOW_DOWNLOADS = ans == "s"

# Nombre de sesión en la URL (si está vacío, usa el nombre de la carpeta)
if "SESSION_NAME" in os.environ:
    raw_session = os.environ["SESSION_NAME"].strip()
else:
    raw_session = input(f"Nombre de sesión para la URL (Enter para '{ROOT_DIR.name}'): ").strip()

if not raw_session:
    raw_session = ROOT_DIR.name

SESSION_NAME = re.sub(r"[^a-zA-Z0-9_-]+", "-", raw_session).strip("-").lower() or "sesion"

# Token fijo opcional (si está vacío, genera uno aleatorio)
if "SHARE_TOKEN" in os.environ:
    raw_token = os.environ["SHARE_TOKEN"].strip()
else:
    raw_token = input("Token fijo opcional (Enter para generar uno aleatorio): ").strip()

SECRET_TOKEN = raw_token or secrets.token_urlsafe(8)

# Prefijo base de todas las rutas
BASE_PREFIX = f"/{SESSION_NAME}/{SECRET_TOKEN}"

IGNORED_DIRS = {
    ".git", "node_modules", "__pycache__", ".venv", "venv",
    "dist", "build", ".idea", ".vscode", "target", "bin", "obj"
}
IGNORED_FILES = {
    ".env", ".env.local", ".env.production", "id_rsa", "id_ed25519",
    "credentials.json", "secrets.json", "package-lock.json", "yarn.lock"
}

IMAGE_EXTS = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".bmp", ".svg"}
VIDEO_EXTS = {".mp4", ".webm", ".mov", ".m4v", ".ogv"}
AUDIO_EXTS = {".mp3", ".wav", ".ogg", ".m4a", ".flac"}
PDF_EXTS = {".pdf"}
DESIGN_EXTS = {".ai", ".psd", ".af", ".afdesign", ".afphoto", ".afpub", ".eps"}

BINARY_EXTS = IMAGE_EXTS | VIDEO_EXTS | AUDIO_EXTS | PDF_EXTS | DESIGN_EXTS | {
    ".avi", ".mkv", ".zip", ".rar", ".7z", ".tar", ".gz",
    ".exe", ".dll", ".so", ".bin", ".iso", ".docx", ".xlsx"
}
MAX_FILE_BYTES = 500_000  # 500 KB por archivo para texto / IA

app = FastAPI(title="Share AI Folder")


def safe_resolve(rel_path: str) -> Path:
    target = (ROOT_DIR / rel_path).resolve()
    try:
        target.relative_to(ROOT_DIR)
    except ValueError:
        raise HTTPException(status_code=403, detail="Acceso denegado.")
    return target


def is_ignored_path(path: Path) -> bool:
    rel_parts = path.relative_to(ROOT_DIR).parts
    for part in rel_parts:
        if part in IGNORED_DIRS:
            return True
    if path.name in IGNORED_FILES or path.name.startswith(".env."):
        return True
    return False


def is_readable_text(path: Path) -> bool:
    if path.suffix.lower() in BINARY_EXTS:
        return False
    try:
        if path.stat().st_size > MAX_FILE_BYTES:
            return False
        with open(path, "rb") as f:
            chunk = f.read(1024)
            if b"\x00" in chunk:
                return False
        return True
    except OSError:
        return False


def build_tree_lines(base_dir: Path, prefix: str = "") -> list[str]:
    lines = []
    try:
        entries = sorted(base_dir.iterdir(), key=lambda p: (not p.is_dir(), p.name.lower()))
    except PermissionError:
        return lines

    visible = [e for e in entries if not is_ignored_path(e)]
    for i, entry in enumerate(visible):
        connector = "└── " if i == len(visible) - 1 else "├── "
        lines.append(f"{prefix}{connector}{entry.name}{'/' if entry.is_dir() else ''}")
        if entry.is_dir():
            extension = "    " if i == len(visible) - 1 else "│   "
            lines.extend(build_tree_lines(entry, prefix + extension))
    return lines


def check_access(session: str, token: str):
    if session != SESSION_NAME or token != SECRET_TOKEN:
        raise HTTPException(status_code=403, detail="Sesión o token inválido o expirado.")


@app.get("/{session}/{token}/bundle.txt", response_class=PlainTextResponse)
def get_bundle(session: str, token: str, dir: str = Query(default="", description="Subcarpeta opcional")):
    check_access(session, token)
    base_dir = safe_resolve(dir) if dir else ROOT_DIR
    if not base_dir.exists() or not base_dir.is_dir():
        raise HTTPException(status_code=404, detail="Subcarpeta no encontrada.")

    rel_label = "/" if base_dir == ROOT_DIR else f"/{base_dir.relative_to(ROOT_DIR).as_posix()}"
    output = [
        f"# Proyecto: {ROOT_DIR.name}",
        f"# Carpeta incluida: {rel_label}",
        "",
        "## Estructura de archivos",
        "```text",
        f"{base_dir.name}/",
        *build_tree_lines(base_dir),
        "```",
        "",
        "## Contenido de los archivos",
        "",
    ]

    for root, dirs, files in os.walk(base_dir):
        dirs[:] = sorted(d for d in dirs if d not in IGNORED_DIRS)
        for fname in sorted(files):
            fpath = Path(root) / fname
            if is_ignored_path(fpath) or not is_readable_text(fpath):
                continue
            rel = fpath.relative_to(ROOT_DIR).as_posix()
            ext = fpath.suffix.lstrip(".")
            try:
                content = fpath.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            output.append(f"### Archivo: `{rel}`")
            output.append(f"```{ext}")
            output.append(content)
            output.append("```")
            output.append("")

    return PlainTextResponse("\n".join(output), media_type="text/plain; charset=utf-8")


@app.get("/{session}/{token}/view/{rel_path:path}")
def view_inline(session: str, token: str, rel_path: str):
    """Sirve el archivo para vista previa en el navegador (inline)."""
    check_access(session, token)
    fpath = safe_resolve(rel_path)
    if not fpath.exists() or not fpath.is_file() or is_ignored_path(fpath):
        raise HTTPException(status_code=404, detail="Archivo no encontrado.")
    headers = {"Content-Disposition": f'inline; filename="{fpath.name}"'}
    return FileResponse(fpath, headers=headers)


@app.get("/{session}/{token}/raw/{rel_path:path}")
def download_raw(session: str, token: str, rel_path: str):
    """Descarga forzada (solo si ALLOW_DOWNLOADS está activo)."""
    check_access(session, token)
    if not ALLOW_DOWNLOADS:
        raise HTTPException(status_code=403, detail="Las descargas están desactivadas (modo solo lectura).")
    fpath = safe_resolve(rel_path)
    if not fpath.exists() or not fpath.is_file() or is_ignored_path(fpath):
        raise HTTPException(status_code=404, detail="Archivo no encontrado.")
    return FileResponse(fpath, filename=fpath.name)


@app.get("/{session}/{token}", response_class=HTMLResponse)
@app.get("/{session}/{token}/", response_class=HTMLResponse)
@app.get("/{session}/{token}/browse/{rel_path:path}", response_class=HTMLResponse)
def browse(session: str, token: str, rel_path: str = ""):
    check_access(session, token)
    target = safe_resolve(rel_path) if rel_path else ROOT_DIR
    if not target.exists() or is_ignored_path(target):
        raise HTTPException(status_code=404, detail="Ruta no encontrada.")

    rel_display = "/" if target == ROOT_DIR else f"/{target.relative_to(ROOT_DIR).as_posix()}"
    dir_query = "" if target == ROOT_DIR else f"?dir={quote(target.relative_to(ROOT_DIR).as_posix())}"
    bundle_url = f"{BASE_PREFIX}/bundle.txt{dir_query}"
    mode_badge = "Lectura y descargas" if ALLOW_DOWNLOADS else "Solo lectura"

    style = """
    <style>
      body { font-family: system-ui, -apple-system, sans-serif; background: #0f172a; color: #e2e8f0; max-width: 1000px; margin: 0 auto; padding: 24px; }
      a { color: #38bdf8; text-decoration: none; }
      a:hover { text-decoration: underline; }
      .header { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; border-bottom: 1px solid #334155; padding-bottom: 16px; margin-bottom: 20px; }
      .btn { background: #2563eb; color: #fff; padding: 10px 14px; border-radius: 8px; font-weight: 600; font-size: 14px; display: inline-block; }
      .btn:hover { background: #1d4ed8; text-decoration: none; }
      .badge { display: inline-block; font-size: 12px; padding: 2px 8px; border-radius: 999px; background: #1e293b; border: 1px solid #334155; color: #94a3b8; margin-left: 8px; }
      .list { list-style: none; padding: 0; margin: 0; border: 1px solid #334155; border-radius: 10px; overflow: hidden; }
      .list li { padding: 10px 14px; border-bottom: 1px solid #1e293b; display: flex; justify-content: space-between; align-items: center; }
      .list li:last-child { border-bottom: none; }
      .list li:hover { background: #1e293b; }
      pre { background: #020617; border: 1px solid #334155; padding: 16px; border-radius: 10px; overflow-x: auto; font-size: 13px; line-height: 1.5; }
      .preview-box { background: #020617; border: 1px solid #334155; border-radius: 10px; padding: 16px; text-align: center; }
      .preview-box img { max-width: 100%; max-height: 75vh; border-radius: 6px; }
      .preview-box video { width: 100%; max-height: 75vh; border-radius: 6px; background: #000; }
      .preview-box audio { width: 100%; max-width: 600px; }
      .preview-box iframe { width: 100%; height: 80vh; border: none; border-radius: 6px; background: #fff; }
      .meta { color: #94a3b8; font-size: 13px; }
    </style>
    """

    if target.is_file():
        parent_rel = target.parent.relative_to(ROOT_DIR).as_posix()
        back_url = f"{BASE_PREFIX}/" if parent_rel == "." else f"{BASE_PREFIX}/browse/{quote(parent_rel)}"
        encoded_rel = quote(target.relative_to(ROOT_DIR).as_posix())
        view_url = f"{BASE_PREFIX}/view/{encoded_rel}"
        raw_url = f"{BASE_PREFIX}/raw/{encoded_rel}"
        ext = target.suffix.lower()

        if ext in IMAGE_EXTS:
            content_html = f"<div class='preview-box'><img src='{view_url}' alt='{html.escape(target.name)}' /></div>"
        elif ext in VIDEO_EXTS:
            content_html = (
                f"<div class='preview-box'>"
                f"<video controls preload='metadata' controlsList='{'nodownload' if not ALLOW_DOWNLOADS else ''}'>"
                f"<source src='{view_url}' />"
                f"Tu navegador no puede reproducir este formato de video.</video></div>"
            )
        elif ext in AUDIO_EXTS:
            content_html = (
                f"<div class='preview-box'>"
                f"<audio controls preload='metadata' controlsList='{'nodownload' if not ALLOW_DOWNLOADS else ''}'>"
                f"<source src='{view_url}' />"
                f"Tu navegador no puede reproducir este audio.</audio></div>"
            )
        elif ext in PDF_EXTS:
            content_html = f"<div class='preview-box'><iframe src='{view_url}#toolbar={1 if ALLOW_DOWNLOADS else 0}'></iframe></div>"
        elif ext in DESIGN_EXTS:
            if ext == ".ai":
                content_html = (
                    f"<div class='preview-box'>"
                    f"<p class='meta'>Vista previa de Adobe Illustrator (.ai) mediante visor PDF del navegador:</p>"
                    f"<iframe src='{view_url}#toolbar={1 if ALLOW_DOWNLOADS else 0}'></iframe></div>"
                )
            else:
                dl_hint = f" Puedes <a href='{raw_url}'>descargarlo aquí</a>." if ALLOW_DOWNLOADS else " Las descargas están desactivadas (solo lectura)."
                content_html = f"<div class='preview-box'><p class='meta'>El formato <strong>{html.escape(ext)}</strong> es un archivo de diseño propietario que el navegador no puede renderizar directamente.{dl_hint}</p></div>"
        elif is_readable_text(target):
            content_html = f"<pre><code>{html.escape(target.read_text(encoding='utf-8', errors='replace'))}</code></pre>"
        else:
            dl_hint = f" Puedes <a href='{raw_url}'>descargarlo aquí</a>." if ALLOW_DOWNLOADS else " Las descargas están desactivadas (solo lectura)."
            content_html = f"<p class='meta'>Archivo binario o mayor a 500 KB.{dl_hint}</p>"

        dl_btn = f"<a class='btn' href='{raw_url}'>Descargar archivo</a>" if ALLOW_DOWNLOADS else f"<span class='badge'>Solo lectura</span>"

        return HTMLResponse(f"""
        <!doctype html><html><head><meta charset='utf-8'><title>{html.escape(target.name)}</title>{style}</head><body>
          <div class='header'>
            <div>
              <div class='meta'><a href='{back_url}'>← Volver</a></div>
              <h2 style='margin:6px 0 0 0;'>{html.escape(rel_display)}</h2>
            </div>
            <div>{dl_btn}</div>
          </div>
          {content_html}
        </body></html>
        """)

    entries = sorted(target.iterdir(), key=lambda p: (not p.is_dir(), p.name.lower()))
    items_html = []
    if target != ROOT_DIR:
        parent_rel = target.parent.relative_to(ROOT_DIR).as_posix()
        up_url = f"{BASE_PREFIX}/" if parent_rel == "." else f"{BASE_PREFIX}/browse/{quote(parent_rel)}"
        items_html.append(f"<li><a href='{up_url}'>.. (subir un nivel)</a><span class='meta'>Carpeta</span></li>")

    for entry in entries:
        if is_ignored_path(entry):
            continue
        erel = quote(entry.relative_to(ROOT_DIR).as_posix())
        if entry.is_dir():
            items_html.append(f"<li><a href='{BASE_PREFIX}/browse/{erel}'>📁 {html.escape(entry.name)}/</a><span class='meta'>Carpeta</span></li>")
        else:
            size_kb = max(1, round(entry.stat().st_size / 1024))
            items_html.append(f"<li><a href='{BASE_PREFIX}/browse/{erel}'>📄 {html.escape(entry.name)}</a><span class='meta'>{size_kb} KB</span></li>")

    return HTMLResponse(f"""
    <!doctype html><html><head><meta charset='utf-8'><title>{html.escape(ROOT_DIR.name)}</title>{style}</head><body>
      <div class='header'>
        <div>
          <div class='meta'>Carpeta compartida: {html.escape(ROOT_DIR.name)} <span class='badge'>{mode_badge}</span></div>
          <h2 style='margin:6px 0 0 0;'>{html.escape(rel_display)}</h2>
        </div>
        <a class='btn' href='{bundle_url}' target='_blank'>Ver bundle.txt (para IA)</a>
      </div>
      <ul class='list'>{''.join(items_html) or '<li class="meta">Carpeta vacía o solo contiene archivos ignorados.</li>'}</ul>
    </body></html>
    """)


@app.get("/", response_class=PlainTextResponse)
def root_blocked():
    raise HTTPException(status_code=403, detail="Se requiere el link completo con el nombre de sesión y token secreto.")


if __name__ == "__main__":
    port = int(os.environ.get("PORT", "8000"))
    print("\n" + "=" * 60)
    print(f"Compartiendo carpeta: {ROOT_DIR}")
    print(f"Modo: {'Lectura + descargas' if ALLOW_DOWNLOADS else 'Solo lectura'}")
    print(f"Prefijo de sesión: {BASE_PREFIX}")
    print(f"Token de esta sesión: {SECRET_TOKEN}")
    print(f"Vista local (humanos): http://localhost:{port}{BASE_PREFIX}/")
    print(f"Link local (para IA):  http://localhost:{port}{BASE_PREFIX}/bundle.txt")
    print("=" * 60 + "\n", flush=True)
    uvicorn.run(app, host="127.0.0.1", port=port)