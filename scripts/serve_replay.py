#!/usr/bin/env python3
"""Serve the built scripted replay, never the repository or a simulation API.

For local development and private tailnet inspection, not public Internet use.
"""

import argparse
import functools
import ipaddress
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlsplit


def serving_addresses(tailnet):
    addresses = ["127.0.0.1"]
    if tailnet is not None:
        address = ipaddress.ip_address(tailnet)
        if address.version != 4 or address not in ipaddress.ip_network("100.64.0.0/10"):
            raise ValueError("tailnet address must be an explicit Tailscale IPv4 address")
        addresses.append(str(address))
    return addresses


class ReplayHandler(SimpleHTTPRequestHandler):
    def send_head(self):
        parts = unquote(urlsplit(self.path).path).split("/")
        if any(part.startswith(".") for part in parts if part):
            self.send_error(403, "Path is not public")
            return None
        root = Path(self.directory).resolve()
        target = Path(self.translate_path(self.path)).resolve()
        candidates = [target]
        if target.is_dir():
            for index in ("index.html", "index.htm"):
                if (target / index).is_file():
                    candidates.append((target / index).resolve())
                    break
        for candidate in candidates:
            if not candidate.is_relative_to(root) or any(
                part.startswith(".") for part in candidate.relative_to(root).parts
            ):
                self.send_error(403, "Path is not public within the replay build")
                return None
        return super().send_head()

    def list_directory(self, path):
        self.send_error(404, "Directory listing is disabled")
        return None

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header(
            "Content-Security-Policy",
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; "
            "img-src 'self' data:; connect-src 'self'; object-src 'none'; "
            "base-uri 'none'; frame-ancestors 'none'",
        )
        super().end_headers()

    def reject_write(self):
        self.send_response(405)
        self.send_header("Allow", "GET, HEAD")
        self.send_header("Content-Length", "0")
        self.end_headers()
        self.close_connection = True

    do_POST = reject_write
    do_PUT = reject_write
    do_PATCH = reject_write
    do_DELETE = reject_write


def create_server(root, address, port):
    root = Path(root).resolve(strict=True)
    if not (root / "index.html").is_file() or not (root / "replay.json").is_file():
        raise ValueError("build the viewer and export replay.json before serving")
    handler = functools.partial(ReplayHandler, directory=str(root))
    return ThreadingHTTPServer((address, port), handler)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tailnet", help="explicit Tailscale IPv4 address; never binds LAN/public")
    parser.add_argument("--port", type=int, default=4173)
    parser.add_argument(
        "--directory", type=Path,
        default=Path(__file__).resolve().parents[1] / "lab" / "replay" / "dist",
    )
    args = parser.parse_args()
    if not 1024 <= args.port <= 65535:
        parser.error("choose an unprivileged port between 1024 and 65535")
    servers = []
    threads = []
    try:
        # Bind every listener before serving any, so a bind failure is explicit.
        for address in serving_addresses(args.tailnet):
            servers.append(create_server(args.directory, address, args.port))
        for server in servers:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            threads.append(thread)
            print(f"Read-only scripted replay: http://{server.server_address[0]}:{args.port}", flush=True)
        threads[0].join()
    except KeyboardInterrupt:
        pass
    finally:
        for server in servers[:len(threads)]:
            server.shutdown()
        for server in servers:
            server.server_close()


if __name__ == "__main__":
    main()
