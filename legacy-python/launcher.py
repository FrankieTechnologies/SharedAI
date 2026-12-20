import os
import re
import shutil
import subprocess
import sys
import threading
import time
import webbrowser
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent
SHARE_SCRIPT = BASE_DIR / "share_ai.py"

URL_PATTERNS = {
    "cloudflared": re.compile(r"https://[a-zA-Z0-9-]+\.trycloudflare\.com"),
    "ngrok": re.compile(r"https://[a-zA-Z0-9-]+\.ngrok[a-zA-Z0-9-]*\.(?:app|dev|io)"),
    "pinggy": re.compile(r"https://[a-zA-Z0-9.-]+\.pinggy\.(?:link|io)"),
    "localhost.run": re.compile(r"https://[a-zA-Z0-9-]+\.(?:app\.)?lhr\.life"),
    "serveo": re.compile(r"https://[a-zA-Z0-9-]+\.serveo(?:usercontent)?\.net"),
    "localtunnel": re.compile(r"https://[a-zA-Z0-9-]+\.loca\.lt"),
    "tailscale": re.compile(r"https://[a-zA-Z0-9.-]+\.ts\.net"),
}

NGROK_CONFIG_PATHS = [
    Path(os.environ.get("LOCALAPPDATA", "")) / "ngrok" / "ngrok.yml",
    Path.home() / ".config" / "ngrok" / "ngrok.yml",
    Path.home() / ".ngrok2" / "ngrok.yml",
]

WIN_NEW_GROUP = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0


def is_installed(cmd: str) -> bool:
    return shutil.which(cmd) is not None


def offer_install_winget(name: str, winget_id: str, cmd_name: str) -> bool:
    if is_installed(cmd_name):
        return True
    print(f"\nNo se encontró '{cmd_name}' instalado en tu sistema.")
    ans = input(f"¿Deseas instalar {name} ahora usando winget? (s/n): ").strip().lower()
    if ans != "s":
        print("Instalación cancelada.")
        return False
    print(f"Instalando {name}...")
    res = subprocess.run(["winget", "install", "--id", winget_id, "-e"], check=False)
    if res.returncode != 0:
        print(f"No se pudo instalar {name} automáticamente. Instálalo manualmente y vuelve a intentar.")
        return False
    print(f"{name} instalado. Si el sistema aún no lo reconoce, cierra y vuelve a abrir PowerShell.")
    return is_installed(cmd_name)


def offer_install_localtunnel() -> bool:
    if is_installed("lt"):
        return True
    if not is_installed("npm"):
        print("\nLocaltunnel requiere Node.js (npm), y no se encontró instalado.")
        if not offer_install_winget("Node.js LTS", "OpenJS.NodeJS.LTS", "npm"):
            return False
    print("\nNo se encontró 'localtunnel' (lt) instalado.")
    ans = input("¿Deseas instalar localtunnel globalmente con npm? (s/n): ").strip().lower()
    if ans != "s":
        print("Instalación cancelada.")
        return False
    res = subprocess.run(["npm", "install", "-g", "localtunnel"], shell=True, check=False)
    if res.returncode != 0:
        print("No se pudo instalar localtunnel automáticamente.")
        return False
    return is_installed("lt")


def ensure_ngrok_auth() -> bool:
    for path in NGROK_CONFIG_PATHS:
        if path.exists():
            try:
                if "authtoken:" in path.read_text(encoding="utf-8", errors="ignore"):
                    return True
            except OSError:
                pass
    auth_url = "https://dashboard.ngrok.com/get-started/your-authtoken"
    print(f"\nngrok necesita tu Authtoken gratuito.")
    print(f"Link directo: {auth_url}")
    if input("¿Quieres abrir ese link en tu navegador? (s/n): ").strip().lower() == "s":
        webbrowser.open(auth_url)
    token = input("Pega tu Authtoken de ngrok y presiona Enter (o Enter para cancelar): ").strip()
    if not token:
        print("Cancelado.")
        return False
    res = subprocess.run(["ngrok", "config", "add-authtoken", token], check=False)
    return res.returncode == 0


def ensure_cf_named_tunnel() -> str | None:
    cf_url = "https://one.dash.cloudflare.com/"
    print("\nPara Cloudflare Named Tunnel necesitas una cuenta gratuita y un túnel creado:")
    print(f"  1) Entra a: {cf_url}")
    print("  2) Ve a Zero Trust > Networks > Tunnels > Create a tunnel (Cloudflared)")
    print("  3) Copia el token del túnel y configúralo apuntando a tu puerto local.")
    if input("¿Quieres abrir Cloudflare Zero Trust en tu navegador? (s/n): ").strip().lower() == "s":
        webbrowser.open(cf_url)
    name_or_token = input("Pega el token o nombre del túnel (Enter para volver al menú): ").strip()
    if not name_or_token:
        return None
    return name_or_token


def ensure_tailscale_ready() -> bool:
    """Verifica si Tailscale está corriendo/logueado; si no, ofrece abrirlo."""
    res = subprocess.run(
        ["tailscale", "status"],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    out = (res.stdout or "").strip()

    if res.returncode == 0 and "NoState" not in out and "Logged out" not in out:
        return True

    print("\nTailscale está instalado, pero no está activo o no has iniciado sesión.")
    if out:
        print(f"Estado actual: {out.splitlines()[0]}")

    ans = input("¿Quieres que abra Tailscale ahora? (s/n): ").strip().lower()
    if ans != "s":
        print("Volviendo al menú...")
        return False

    app_paths = [
        Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Tailscale" / "tailscale-ipn.exe",
        Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Tailscale" / "tailscale-ipn.exe",
    ]
    opened = False
    for p in app_paths:
        if p.exists():
            subprocess.Popen([str(p)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            opened = True
            break

    if not opened:
        print("No se encontró el ejecutable de la app. Intentando con 'tailscale up'...")
        subprocess.Popen(["tailscale", "up"])
    else:
        print("Se abrió la app de Tailscale. Inicia sesión si te lo pide.")

    input("Cuando Tailscale esté conectado, presiona Enter para continuar (o Ctrl+C para volver): ")

    check = subprocess.run(
        ["tailscale", "status"],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    check_out = (check.stdout or "").strip()
    if check.returncode == 0 and "NoState" not in check_out and "Logged out" not in check_out:
        return True

    print(f"Tailscale aún no parece estar conectado ({check_out.splitlines()[0] if check_out else 'sin respuesta'}).")
    return False


def choose_service() -> tuple[str, str] | None:
    services = [
        ("1", "Cloudflare Quick Tunnel (trycloudflare.com, sin cuenta)", "cloudflared"),
        ("2", "Cloudflare Named Tunnel (cuenta gratuita, más estable)", "cloudflared"),
        ("3", "ngrok", "ngrok"),
        ("4", "Pinggy (SSH)", "ssh"),
        ("5", "localhost.run (SSH)", "ssh"),
        ("6", "Serveo (SSH)", "ssh"),
        ("7", "Localtunnel (npm / Node.js)", "lt"),
        ("8", "Tailscale Funnel (cuenta gratuita, sin advertencias)", "tailscale"),
        ("9", "GitHub Gist (subir código / ver o eliminar Gists)", "gist"),
        ("0", "Salir", ""),
    ]

    print("\n¿Con qué servicio deseas exponer la carpeta?")
    for key, label, cmd in services:
        if key == "0":
            print(f"  {key}) {label}")
        elif cmd == "gist":
            print(f"  {key}) {label} [listo]")
        else:
            status = "instalado" if is_installed(cmd) else "no instalado"
            print(f"  {key}) {label} [{status}]")

    while True:
        choice = input("\nElige una opción (0-9): ").strip()
        if choice == "0":
            return None
        elif choice == "1":
            if offer_install_winget("Cloudflare Tunnel", "Cloudflare.cloudflared", "cloudflared"):
                return "cloudflared", ""
        elif choice == "2":
            if offer_install_winget("Cloudflare Tunnel", "Cloudflare.cloudflared", "cloudflared"):
                extra = ensure_cf_named_tunnel()
                if extra:
                    return "cloudflared_named", extra
        elif choice == "3":
            if offer_install_winget("ngrok", "Ngrok.Ngrok", "ngrok"):
                if ensure_ngrok_auth():
                    return "ngrok", ""
        elif choice == "4":
            if is_installed("ssh"):
                return "pinggy", ""
            print("No se encontró 'ssh' en tu sistema (OpenSSH Client de Windows).")
        elif choice == "5":
            if is_installed("ssh"):
                return "localhost.run", ""
            print("No se encontró 'ssh' en tu sistema (OpenSSH Client de Windows).")
        elif choice == "6":
            if is_installed("ssh"):
                return "serveo", ""
            print("No se encontró 'ssh' en tu sistema (OpenSSH Client de Windows).")
        elif choice == "7":
            if offer_install_localtunnel():
                return "localtunnel", ""
        elif choice == "8":
            if offer_install_winget("Tailscale", "Tailscale.Tailscale", "tailscale"):
                if ensure_tailscale_ready():
                    return "tailscale", ""
        elif choice == "9":
            return "gist", ""
        else:
            print("Opción inválida. Escribe un número del 0 al 9.")


def stream_server(proc: subprocess.Popen, token_holder: dict, ready_event: threading.Event):
    prefix_re = re.compile(r"Prefijo de sesi.n:\s*(\S+)")
    token_re = re.compile(r"Token de esta sesi.n:\s*(\S+)")
    for line in proc.stdout:
        print(f"[SERVER] {line}", end="")
        pmatch = prefix_re.search(line)
        if pmatch and not token_holder.get("prefix"):
            token_holder["prefix"] = pmatch.group(1)
        tmatch = token_re.search(line)
        if tmatch and not token_holder.get("token"):
            token_holder["token"] = tmatch.group(1)
        if "Uvicorn running" in line and token_holder.get("prefix"):
            ready_event.set()


def print_active_links(service: str, public_url: str, prefix: str):
    print("\n" + "=" * 64)
    print(f"TUNEL ACTIVO ({service})")
    print(f"Vista para humanos: {public_url}{prefix}/")
    print(f"Link para IA:       {public_url}{prefix}/bundle.txt")
    print("Presiona Ctrl+C para cancelar este túnel y elegir otro.")
    print("=" * 64 + "\n")


def stream_tunnel(proc: subprocess.Popen, service: str, token_holder: dict):
    pattern = URL_PATTERNS.get(service)
    printed_links = False
    for line in proc.stdout:
        if (
            service in ("localhost.run", "pinggy", "serveo", "localtunnel", "tailscale", "cloudflared_named")
            or "trycloudflare" in line
            or "ngrok" in line
            or "ERR_" in line
        ):
            print(f"[TUNNEL] {line}", end="")
        if pattern and not printed_links:
            match = pattern.search(line)
            if match:
                public_url = match.group(0).rstrip("/")
                printed_links = True
                fallback = f"/{token_holder.get('token', '')}"
                print_active_links(service, public_url, token_holder.get("prefix", fallback))


def build_tunnel_cmd(service: str, port: str, extra: str) -> list[str]:
    if service == "cloudflared":
        return ["cloudflared", "tunnel", "--url", f"http://127.0.0.1:{port}"]
    if service == "cloudflared_named":
        if len(extra) > 40:
            return ["cloudflared", "tunnel", "run", "--token", extra]
        return ["cloudflared", "tunnel", "run", extra]
    if service == "ngrok":
        return ["ngrok", "http", port, "--log", "stdout", "--log-format", "logfmt"]
    if service == "pinggy":
        return [
            "ssh", "-tt",
            "-o", "StrictHostKeyChecking=no",
            "-o", "ServerAliveInterval=30",
            "-o", "NumberOfPasswordPrompts=0",
            "-p", "443",
            f"-R0:127.0.0.1:{port}",
            "a.pinggy.io",
        ]
    if service == "serveo":
        return [
            "ssh",
            "-o", "StrictHostKeyChecking=no",
            "-o", "ServerAliveInterval=30",
            "-R", f"80:127.0.0.1:{port}",
            "serveo.net",
        ]
    if service == "localtunnel":
        return ["lt", "--port", port]
    if service == "tailscale":
        return ["tailscale", "funnel", f"http://127.0.0.1:{port}"]
    return [
        "ssh",
        "-o", "StrictHostKeyChecking=no",
        "-o", "ServerAliveInterval=60",
        "-R", f"80:127.0.0.1:{port}",
        "nokey@localhost.run",
    ]


def stop_process(proc: subprocess.Popen):
    if proc and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()


def main():
    if not SHARE_SCRIPT.exists():
        print(f"Error: No se encontró {SHARE_SCRIPT}. Pon launcher.py en la misma carpeta que share_ai.py.")
        sys.exit(1)

    folder = input("Arrastra o pega la ruta de la carpeta que quieres compartir:\n> ").strip().strip('"')
    if not Path(folder).exists():
        print(f"Error: La carpeta '{folder}' no existe.")
        sys.exit(1)

    port_str = input("Puerto a usar (Enter para 8000): ").strip()
    port = port_str if port_str else "8000"
    if not port.isdigit() or not (1 <= int(port) <= 65535):
        print("Error: Puerto inválido.")
        sys.exit(1)

    env = os.environ.copy()
    env["PORT"] = port
    env["PYTHONUNBUFFERED"] = "1"

    dl_ans = input("¿Permitir descargar archivos? (s/n, Enter para solo lectura): ").strip().lower()
    env["ALLOW_DOWNLOADS"] = "1" if dl_ans == "s" else "0"

    session_name = input(f"Nombre de sesión para la URL (Enter para '{Path(folder).name}'): ").strip()
    env["SESSION_NAME"] = session_name

    custom_token = input("Token fijo opcional (Enter para generar uno aleatorio): ").strip()
    env["SHARE_TOKEN"] = custom_token

    print(f"\nIniciando share_ai.py en http://127.0.0.1:{port} ...")
    server_proc = subprocess.Popen(
        [sys.executable, str(SHARE_SCRIPT), folder],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        env=env,
        bufsize=1,
        creationflags=WIN_NEW_GROUP,
    )

    token_holder = {}
    ready_event = threading.Event()
    threading.Thread(target=stream_server, args=(server_proc, token_holder, ready_event), daemon=True).start()

    if not ready_event.wait(timeout=15):
        print("No se pudo detectar el prefijo/token de sesión a tiempo.")
        stop_process(server_proc)
        sys.exit(1)

    try:
        while server_proc.poll() is None:
            selection = choose_service()
            if selection is None:
                break
            service, extra = selection

            if service == "gist":
                gist_script = BASE_DIR / "push_gist.py"
                if not gist_script.exists():
                    print(f"Error: No se encontró {gist_script}.")
                else:
                    subprocess.run([sys.executable, str(gist_script), folder], check=False)
                continue

            tunnel_cmd = build_tunnel_cmd(service, port, extra)
            print(f"\nIniciando túnel con {service} en el puerto {port}...")
            print("(Presiona Ctrl+C en cualquier momento para cancelar este servicio y volver al menú)\n")

            if service == "cloudflared_named":
                prefix = token_holder.get("prefix", "")
                print(f"Usa tu dominio configurado en Cloudflare + {prefix}/ o {prefix}/bundle.txt\n")

            use_shell = service == "localtunnel"
            tunnel_proc = subprocess.Popen(
                tunnel_cmd,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                encoding="utf-8",
                errors="replace",
                bufsize=1,
                shell=use_shell,
                creationflags=WIN_NEW_GROUP,
            )

            threading.Thread(target=stream_tunnel, args=(tunnel_proc, service, token_holder), daemon=True).start()

            try:
                while server_proc.poll() is None and tunnel_proc.poll() is None:
                    time.sleep(0.3)
                if tunnel_proc.poll() is not None:
                    print(f"\n[AVISO] El túnel '{service}' se cerró.")
            except KeyboardInterrupt:
                print(f"\nCancelando túnel '{service}'...")
            finally:
                stop_process(tunnel_proc)

            again = input("\n¿Deseas volver al menú para elegir otro servicio? (s/n): ").strip().lower()
            if again != "s":
                break
    finally:
        print("\nCerrando share_ai.py...")
        stop_process(server_proc)
        print("Todo detenido.")


if __name__ == "__main__":
    main()