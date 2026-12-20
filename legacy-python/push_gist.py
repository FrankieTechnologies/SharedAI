import fnmatch
import json
import os
import sys
import urllib.error
import urllib.request
from datetime import datetime
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent
TOKEN_FILE = BASE_DIR / ".github_gist_token"
BUNDLES_FILE = BASE_DIR / "gists_bundles.json"

IGNORED_DIRS = {
    ".git", "node_modules", "__pycache__", ".venv", "venv",
    "dist", "build", ".idea", ".vscode", "target", "bin", "obj"
}
IGNORED_FILES = {
    ".env", ".env.local", ".env.production", "id_rsa", "id_ed25519",
    "credentials.json", "secrets.json", "package-lock.json", "yarn.lock",
    "Cargo.lock", "poetry.lock", "composer.lock", "Gemfile.lock",
    "LICENSE", "LICENSE.md", "LICENSE.txt", "CHANGELOG.md",
    ".github_gist_token", "gists_bundles.json"
}
BINARY_EXTS = {
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".bmp", ".svg",
    ".mp4", ".mp3", ".wav", ".avi", ".mkv", ".mov",
    ".zip", ".rar", ".7z", ".tar", ".gz",
    ".exe", ".dll", ".so", ".bin", ".iso", ".pdf", ".docx", ".xlsx",
    ".ai", ".psd", ".af", ".afdesign", ".afphoto", ".afpub", ".eps"
}
MAX_FILE_BYTES = 500_000


def load_bundles() -> list[dict]:
    if not BUNDLES_FILE.exists():
        return []
    try:
        return json.loads(BUNDLES_FILE.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return []


def save_bundles(bundles: list[dict]) -> None:
    BUNDLES_FILE.write_text(json.dumps(bundles, indent=2, ensure_ascii=False), encoding="utf-8")


def prompt_new_token() -> str | None:
    print("\nNecesitas un GitHub Personal Access Token con permiso 'gist'.")
    print("Créalo aquí: https://github.com/settings/tokens (Tokens classic -> marca solo 'gist')")
    tok = input("Pega tu nuevo GitHub Token (Enter para cancelar): ").strip()
    if not tok:
        return None

    save = input("¿Guardar este token localmente en '.github_gist_token'? (s/n): ").strip().lower()
    if save == "s":
        TOKEN_FILE.write_text(tok, encoding="utf-8")
        print(f"Token guardado en {TOKEN_FILE.name}.")
    return tok


def get_github_token() -> str | None:
    env_tok = os.environ.get("GITHUB_TOKEN", "").strip()
    if env_tok:
        return env_tok
    if TOKEN_FILE.exists():
        saved = TOKEN_FILE.read_text(encoding="utf-8", errors="ignore").strip()
        if saved:
            return saved
    return prompt_new_token()


def mask_token(token: str) -> str:
    if len(token) <= 8:
        return "*" * len(token)
    return f"{token[:4]}...{token[-4:]}"


def github_request(token: str, method: str, url: str, payload: dict | None = None):
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    req = urllib.request.Request(
        url,
        data=data,
        headers={
            "Authorization": f"Bearer {token}",
            "Accept": "application/vnd.github+json",
            "User-Agent": "ShareAI-Gist-Script",
            "Content-Type": "application/json",
        },
        method=method,
    )
    with urllib.request.urlopen(req) as resp:
        body = resp.read().decode("utf-8")
        return json.loads(body) if body else None


def is_ignored(root: Path, path: Path) -> bool:
    for part in path.relative_to(root).parts:
        if part in IGNORED_DIRS:
            return True
    if path.name in IGNORED_FILES or path.name.startswith(".env."):
        return True
    return False


def is_text(path: Path) -> bool:
    if path.suffix.lower() in BINARY_EXTS:
        return False
    try:
        if path.stat().st_size > MAX_FILE_BYTES:
            return False
        with open(path, "rb") as f:
            return b"\x00" not in f.read(1024)
    except OSError:
        return False


def collect_file_blocks(root: Path, include_patterns: list[str] | None = None) -> list[tuple[str, str]]:
    blocks = []
    for current, dirs, files in os.walk(root):
        dirs[:] = sorted(d for d in dirs if d not in IGNORED_DIRS)
        for fname in sorted(files):
            fpath = Path(current) / fname
            if is_ignored(root, fpath) or not is_text(fpath):
                continue
            rel = fpath.relative_to(root).as_posix()
            if include_patterns:
                if not any(fnmatch.fnmatch(rel, pat) or fnmatch.fnmatch(fname, pat) for pat in include_patterns):
                    continue
            ext = fpath.suffix.lstrip(".")
            content = fpath.read_text(encoding="utf-8", errors="replace")
            block = f"### Archivo: `{rel}`\n```{ext}\n{content}\n```\n"
            blocks.append((rel, block))
    return blocks


def split_blocks_into_chunks(root_name: str, blocks: list[tuple[str, str]], max_bytes: int) -> list[str]:
    if not blocks:
        return []

    chunks: list[list[str]] = []
    current_chunk: list[str] = []
    current_size = 0
    header_reserve = 120

    for _rel, block in blocks:
        b_size = len(block.encode("utf-8"))
        if current_chunk and (current_size + b_size + header_reserve > max_bytes):
            chunks.append(current_chunk)
            current_chunk = [block]
            current_size = b_size
        else:
            current_chunk.append(block)
            current_size += b_size

    if current_chunk:
        chunks.append(current_chunk)

    total = len(chunks)
    result = []
    for idx, ch in enumerate(chunks, start=1):
        title = f"# Proyecto: {root_name}" + (f" (Parte {idx}/{total})" if total > 1 else "")
        result.append(f"{title}\n\n## Contenido de los archivos\n\n" + "\n".join(ch))
    return result


def create_gist(token: str, description: str, filename: str, content: str, public: bool) -> dict:
    payload = {
        "description": description,
        "public": public,
        "files": {filename: {"content": content}},
    }
    return github_request(token, "POST", "https://api.github.com/gists", payload)


def list_gists(token: str, per_page: int = 30) -> list[dict]:
    return github_request(token, "GET", f"https://api.github.com/gists?per_page={per_page}") or []


def delete_gist(token: str, gist_id: str) -> None:
    github_request(token, "DELETE", f"https://api.github.com/gists/{gist_id}")


def print_gist_links(gist: dict):
    files = gist.get("files", {})
    first_file = next(iter(files.values()), {})
    raw_url = first_file.get("raw_url", "(sin raw_url)")
    vis = "Público" if gist.get("public") else "Secreto (no listado)"
    print("\n" + "=" * 64)
    print(f"GIST ({vis}) - ID: {gist.get('id')}")
    print(f"Descripción:        {gist.get('description') or '(sin descripción)'}")
    print(f"Vista web:          {gist.get('html_url')}")
    print(f"Link raw (para IA): {raw_url}")
    print("=" * 64)


def print_bundle_for_ai(bundle: dict):
    parts = bundle.get("parts", [])
    total = len(parts)
    vis = "Público" if bundle.get("public") else "Secreto (no listado)"
    print("\n" + "=" * 64)
    print(f"COPIA Y PEGA ESTO EN LA IA ({bundle['name']} - {total} parte(s) - {vis}):")
    print("=" * 64)
    print(f"Aquí tienes el código del proyecto '{bundle['name']}' dividido en {total} enlace(s) raw:")
    for idx, p in enumerate(parts, start=1):
        print(f"Parte {idx}/{total}: {p['raw_url']}")
    print("=" * 64 + "\n")


def delete_bundle_all(token: str, bundle: dict) -> bool:
    parts = bundle.get("parts", [])
    ok = True
    for p in parts:
        try:
            delete_gist(token, p["id"])
            print(f"  Eliminado: {p['id']} ({p.get('label', 'parte')})")
        except urllib.error.HTTPError as e:
            if e.code == 404:
                print(f"  Ya no existía en GitHub: {p['id']}")
            else:
                print(f"  Error al eliminar {p['id']} ({e.code}): {e.reason}")
                ok = False
    return ok


def upload_flow(token: str, default_folder: str | None = None) -> str:
    folder_str = default_folder or input("Arrastra o pega la carpeta a subir:\n> ").strip().strip('"')
    root = Path(folder_str).resolve()
    if not root.exists() or not root.is_dir():
        print(f"Error: La carpeta '{root}' no existe.")
        return token

    sub = input(f"Subcarpeta dentro de '{root.name}' (Enter para toda la carpeta): ").strip().strip('"')
    if sub:
        target_root = (root / sub).resolve()
        if not target_root.exists() or not target_root.is_dir():
            print(f"Error: La subcarpeta '{target_root}' no existe.")
            return token
    else:
        target_root = root

    print("\nFiltro de archivos opcional (separado por comas). Ejemplos: *.rs, src/*, templates/inno/*.iss")
    pat_str = input("Patrones a incluir (Enter para todos los archivos de texto): ").strip()
    include_patterns = [p.strip() for p in pat_str.split(",") if p.strip()] if pat_str else None

    blocks = collect_file_blocks(target_root, include_patterns)
    if not blocks:
        print("\nNo se encontraron archivos que coincidan con esos filtros.")
        return token

    total_bytes = sum(len(b.encode("utf-8")) for _, b in blocks)
    print(f"\nSe encontraron {len(blocks)} archivos ({round(total_bytes / 1024, 1)} KB en total).")

    print("\n¿Cómo quieres subirlo?")
    print("  1) Subirlo completo en un solo Gist")
    print("  2) Dividirlo automáticamente en un bundle de varios Gists")
    mode = input("Elige una opción (1-2, Enter para 1): ").strip()

    if mode == "2":
        split_str = input("Tamaño máximo por Gist en KB (Enter para 18 KB): ").strip()
        max_bytes = int(split_str) * 1024 if (split_str.isdigit() and int(split_str) > 0) else 18 * 1024
    else:
        max_bytes = total_bytes + 1024 * 1024

    chunks = split_blocks_into_chunks(target_root.name, blocks, max_bytes)
    print(f"Se crearán {len(chunks)} Gist(s).")

    desc_base = input(f"Descripción base (Enter para 'Bundle IA: {target_root.name}'): ").strip() or f"Bundle IA: {target_root.name}"
    vis = input("¿Gist(s) público(s)? (s = público / n = secreto, no listado): ").strip().lower()
    is_public = vis == "s"

    created_parts = []
    try:
        for idx, content in enumerate(chunks, start=1):
            suffix = f" (Parte {idx}/{len(chunks)})" if len(chunks) > 1 else ""
            fname = f"bundle_part_{idx}.md" if len(chunks) > 1 else "bundle.md"
            print(f"Subiendo Gist {idx}/{len(chunks)} ({round(len(content.encode('utf-8')) / 1024, 1)} KB)...")
            gist = create_gist(token, f"{desc_base}{suffix}", fname, content, is_public)
            first_file = next(iter(gist.get("files", {}).values()), {})
            created_parts.append({
                "id": gist["id"],
                "label": f"Parte {idx}/{len(chunks)}" if len(chunks) > 1 else "Único",
                "html_url": gist["html_url"],
                "raw_url": first_file.get("raw_url", ""),
            })

        bundle = {
            "name": desc_base,
            "created_at": datetime.now().strftime("%Y-%m-%d %H:%M"),
            "public": is_public,
            "parts": created_parts,
        }
        bundles = load_bundles()
        bundles.insert(0, bundle)
        save_bundles(bundles)

        print_bundle_for_ai(bundle)

        after = input("¿Dejar este bundle activo o eliminarlo completo ahora? (d = dejar / e = eliminar todo): ").strip().lower()
        if after == "e":
            delete_bundle_all(token, bundle)
            bundles.pop(0)
            save_bundles(bundles)
            print("Bundle eliminado por completo.")
    except urllib.error.HTTPError as e:
        print(f"Error de GitHub API ({e.code}): {e.reason}")
        if e.code == 401:
            print("El token no es válido o expiró. Usa la opción 4 para cambiarlo.")
    except Exception as e:
        print(f"Error: {e}")

    return token


def manage_bundles_menu(token: str):
    bundles = load_bundles()
    if not bundles:
        print("\nNo tienes bundles guardados localmente todavía.")
        return

    print("\nTus Bundles de Gists:")
    for idx, b in enumerate(bundles, start=1):
        vis = "Público" if b.get("public") else "Secreto"
        n_parts = len(b.get("parts", []))
        print(f"  {idx}) [{vis}] {b['name']} ({n_parts} parte(s)) - {b.get('created_at', '')}")

    sel = input("\nElige el número de bundle (0 para volver): ").strip()
    if not sel.isdigit():
        return
    num = int(sel)
    if num == 0 or not (1 <= num <= len(bundles)):
        return

    bundle = bundles[num - 1]
    print_bundle_for_ai(bundle)

    print("Opciones para este bundle:")
    print("  1) Eliminar TODO el bundle completo")
    print("  2) Eliminar solo una parte específica")
    print("  0) Volver")
    act = input("Elige una opción (0-2): ").strip()

    if act == "1":
        if input(f"¿Confirmas eliminar las {len(bundle['parts'])} parte(s) de '{bundle['name']}'? (s/n): ").strip().lower() == "s":
            delete_bundle_all(token, bundle)
            bundles.pop(num - 1)
            save_bundles(bundles)
            print("Bundle eliminado por completo.")
    elif act == "2":
        parts = bundle.get("parts", [])
        for pidx, p in enumerate(parts, start=1):
            print(f"  {pidx}) {p.get('label')} - ID: {p['id']} - {p['raw_url']}")
        psel = input("\nNúmero de parte a eliminar (0 para cancelar): ").strip()
        if psel.isdigit() and 1 <= int(psel) <= len(parts):
            target_part = parts[int(psel) - 1]
            try:
                delete_gist(token, target_part["id"])
                print(f"Parte '{target_part['id']}' eliminada de GitHub.")
            except urllib.error.HTTPError as e:
                if e.code == 404:
                    print("Ya no existía en GitHub, se quitará del bundle local.")
                else:
                    print(f"Error al eliminar ({e.code}): {e.reason}")
                    return
            parts.pop(int(psel) - 1)
            if not parts:
                bundles.pop(num - 1)
                print("El bundle se quedó sin partes y se removió de la lista.")
            save_bundles(bundles)


def manage_gists_interactive(default_folder: str | None = None):
    token = get_github_token()
    if not token:
        return

    while True:
        print(f"\n--- GitHub Gist (Token activo: {mask_token(token)}) ---")
        print("  1) Subir carpeta / subcarpeta (completo o bundle dividido)")
        print("  2) Ver / gestionar bundles (listado para IA o eliminar todo/parte)")
        print("  3) Ver todos mis Gists en GitHub (individuales)")
        print("  4) Cambiar / editar token de GitHub")
        print("  0) Volver al menú principal")
        op = input("\nElige una opción (0-4): ").strip()

        if op == "0":
            return
        if op == "1":
            token = upload_flow(token, default_folder)
        elif op == "2":
            manage_bundles_menu(token)
        elif op == "3":
            try:
                gists = list_gists(token)
            except urllib.error.HTTPError as e:
                print(f"Error de GitHub API ({e.code}): {e.reason}")
                if e.code == 401:
                    if input("¿Quieres cambiar el token ahora? (s/n): ").strip().lower() == "s":
                        new_tok = prompt_new_token()
                        if new_tok:
                            token = new_tok
                continue
            except Exception as e:
                print(f"Error: {e}")
                continue

            if not gists:
                print("\nNo tienes Gists en tu cuenta de GitHub.")
                continue

            print("\nTus Gists:")
            for idx, g in enumerate(gists, start=1):
                vis = "Público" if g.get("public") else "Secreto"
                desc = g.get("description") or "(sin descripción)"
                fname = next(iter(g.get("files", {}).keys()), "archivo")
                print(f"  {idx}) [{vis}] {desc} ({fname}) - ID: {g.get('id')}")

            sel = input("\nElige el número de Gist (0 para volver): ").strip()
            if not sel.isdigit():
                continue
            num = int(sel)
            if num == 0 or not (1 <= num <= len(gists)):
                continue

            chosen = gists[num - 1]
            print_gist_links(chosen)
            action = input("¿Deseas eliminarlo? (e = eliminar / Enter = volver): ").strip().lower()
            if action == "e":
                confirm = input(f"Confirmar eliminación de '{chosen.get('id')}' (s/n): ").strip().lower()
                if confirm == "s":
                    try:
                        delete_gist(token, chosen["id"])
                        print("Gist eliminado correctamente.")
                    except urllib.error.HTTPError as e:
                        print(f"Error al eliminar ({e.code}): {e.reason}")
        elif op == "4":
            new_tok = prompt_new_token()
            if new_tok:
                token = new_tok
                print("Token actualizado.")
        else:
            print("Opción inválida.")


if __name__ == "__main__":
    arg_folder = sys.argv[1] if len(sys.argv) > 1 else None
    manage_gists_interactive(arg_folder)