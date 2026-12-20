# SPDX-License-Identifier: AGPL-3.0-only
"""The weights download keeps what it has and picks up from there.

The tests run a small server on this computer, so the bytes never cross the
network, and stop the first attempt halfway the way a broken connection does.
"""

import hashlib
import http.server
import io
import os
import sys
import tempfile
import threading
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

import setup_models  # noqa: E402

SIZE = 512 * 1024
PAYLOAD = bytes((index * 7 + 11) % 256 for index in range(SIZE))
DIGEST = hashlib.sha256(PAYLOAD).hexdigest()


class Handler(http.server.BaseHTTPRequestHandler):
    stop_after = 0

    def do_GET(self):  # noqa: N802
        start = 0
        header = self.headers.get("Range", "")
        if header.startswith("bytes="):
            start = int(header[len("bytes=") :].split("-")[0])
        body = PAYLOAD[start:]
        if self.stop_after:
            body = body[: self.stop_after]
        self.send_response(206 if start else 200)
        if start:
            self.send_header("Content-Range", f"bytes {start}-{SIZE - 1}/{SIZE}")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        if self.stop_after and len(body) < len(PAYLOAD) - start:
            self.wfile.flush()
            self.close_connection = True

    def log_message(self, *args):
        pass


class DownloadResume(unittest.TestCase):
    def serve(self, stop_after=0):
        Handler.stop_after = stop_after
        self.server = http.server.HTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        port = self.server.server_address[1]
        return f"http://127.0.0.1:{port}/weights.pth"

    def tearDown(self):
        if getattr(self, "server", None):
            self.server.shutdown()
            self.server.server_close()

    def test_a_stopped_download_keeps_its_bytes_and_resumes_from_there(self):
        folder = Path(tempfile.mkdtemp())
        target = folder / "weights.pth"
        part = target.with_suffix(".pth.part")
        url = self.serve(stop_after=180_000)
        out = io.StringIO()
        with self.assertRaises(SystemExit), redirect_stdout(out):
            setup_models.download(url, target, DIGEST, SIZE)
        self.assertFalse(target.exists())
        self.assertEqual(part.stat().st_size, 180_000)
        self.assertIn("kept      180000 bytes", out.getvalue())
        self.server.shutdown()
        self.server.server_close()

        url = self.serve()
        out = io.StringIO()
        with redirect_stdout(out):
            setup_models.download(url, target, DIGEST, SIZE)
        self.assertIn("resuming at 180000 bytes", out.getvalue())
        self.assertFalse(part.exists())
        self.assertEqual(target.read_bytes(), PAYLOAD)

    def test_a_second_run_over_a_whole_file_leaves_it_alone(self):
        folder = Path(tempfile.mkdtemp())
        target = folder / "weights.pth"
        target.write_bytes(PAYLOAD)
        out = io.StringIO()
        with redirect_stdout(out):
            setup_models.download("http://127.0.0.1:1/weights.pth", target, DIGEST, SIZE)
        self.assertIn("present   weights.pth", out.getvalue())

    def test_a_mirror_replaces_the_published_source(self):
        os.environ["DICTATE_MODELS_SOURCE"] = "http://127.0.0.1:9/mirror"
        try:
            self.assertEqual(
                setup_models.mirrored("https://huggingface.co/coqui/XTTS-v2/resolve/main/model.pth"),
                "http://127.0.0.1:9/mirror/model.pth",
            )
        finally:
            del os.environ["DICTATE_MODELS_SOURCE"]
        self.assertEqual(
            setup_models.mirrored("https://huggingface.co/coqui/XTTS-v2/resolve/main/model.pth"),
            "https://huggingface.co/coqui/XTTS-v2/resolve/main/model.pth",
        )


if __name__ == "__main__":
    unittest.main()
