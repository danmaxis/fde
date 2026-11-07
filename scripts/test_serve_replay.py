"""Read-only serving checks; no frontend build or tailnet required."""

import http.client
import tempfile
import threading
import unittest
from pathlib import Path

from scripts.serve_replay import create_server, serving_addresses


class ReplayServerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "dist"
        self.root.mkdir()
        (self.root / "index.html").write_text("<h1>Scripted replay</h1>")
        (self.root / "replay.json").write_text('{"schema_version":1}')
        (self.root / "assets").mkdir()
        (self.root / "assets" / "app.js").write_text("console.log('read only')")
        outside = Path(self.temp.name) / "outside.txt"
        outside.write_text("not public")
        (self.root / "escape.txt").symlink_to(outside)
        self.server = create_server(self.root, "127.0.0.1", 0)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.addCleanup(self.stop)

    def stop(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()

    def request(self, method, path, body=None):
        connection = http.client.HTTPConnection(*self.server.server_address, timeout=5)
        self.addCleanup(connection.close)
        connection.request(method, path, body=body)
        response = connection.getresponse()
        return response.status, dict(response.getheaders()), response.read()

    def test_serves_built_page_assets_and_snapshot_with_security_headers(self):
        for path in ["/", "/assets/app.js", "/replay.json"]:
            status, headers, body = self.request("GET", path)
            self.assertEqual(status, 200)
            self.assertTrue(body)
            self.assertEqual(headers["X-Content-Type-Options"], "nosniff")
            self.assertEqual(headers["Cache-Control"], "no-store")
            self.assertIn("script-src 'self'", headers["Content-Security-Policy"])

    def test_write_methods_are_rejected_without_changing_snapshot(self):
        before = (self.root / "replay.json").read_bytes()
        for method in ["POST", "PUT", "PATCH", "DELETE"]:
            status, headers, _ = self.request(method, "/replay.json", b"not a command")
            self.assertEqual(status, 405)
            self.assertEqual(headers["Allow"], "GET, HEAD")
        self.assertEqual((self.root / "replay.json").read_bytes(), before)

    def test_directory_listing_traversal_hidden_files_and_symlink_escape_are_denied(self):
        self.assertEqual(self.request("GET", "/assets/")[0], 404)
        for path in ["/../outside.txt", "/%2e%2e/outside.txt", "/.env", "/escape.txt"]:
            self.assertEqual(self.request("GET", path)[0], 403, path)
        self.assertEqual(self.request("GET", "/missing")[0], 404)

    def test_head_returns_headers_without_body(self):
        status, _, body = self.request("HEAD", "/replay.json")
        self.assertEqual(status, 200)
        self.assertEqual(body, b"")

    def test_root_index_symlink_cannot_escape_build(self):
        (self.root / "index.html").unlink()
        (self.root / "index.html").symlink_to(Path(self.temp.name) / "outside.txt")
        self.assertEqual(self.request("GET", "/")[0], 403)

    def test_nested_directory_index_cannot_escape_build(self):
        (self.root / "assets" / "index.html").symlink_to(
            Path(self.temp.name) / "outside.txt"
        )
        self.assertEqual(self.request("GET", "/assets/")[0], 403)

    def test_symlink_cannot_expose_hidden_build_file(self):
        (self.root / ".private").write_text("not public")
        (self.root / "alias.txt").symlink_to(self.root / ".private")
        self.assertEqual(self.request("GET", "/alias.txt")[0], 403)

    def test_only_localhost_and_explicit_tailnet_address_are_selected(self):
        self.assertEqual(serving_addresses(None), ["127.0.0.1"])
        self.assertEqual(
            serving_addresses("100.118.107.55"), ["127.0.0.1", "100.118.107.55"]
        )
        for address in ["0.0.0.0", "192.168.1.1", "8.8.8.8", "::", "localhost"]:
            with self.assertRaises(ValueError):
                serving_addresses(address)


if __name__ == "__main__":
    unittest.main()
