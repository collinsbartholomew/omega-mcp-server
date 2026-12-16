#!/usr/bin/env python3
"""A stub provider for the bridge's end-to-end verification.

Answers /v1/models with a small catalogue and /v1/chat/completions with a
fixed completion, so the Rust bridge can be driven through its whole path
without touching a real provider. Used by the port's own verification.
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 18099
MODELS = ["test-model", "other-model"]


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_args):
        pass

    def _json(self, status, payload):
        body = json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.startswith("/v1/models"):
            self._json(
                200,
                {
                    "object": "list",
                    "data": [
                        {"id": model, "object": "model"}
                        for model in MODELS
                    ],
                },
            )
        else:
            self._json(404, {"error": "unknown path"})

    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length) if length else b""
        path = self.path.split("?")[0]
        try:
            request = json.loads(raw or b"{}")
        except ValueError:
            return self._json(400, {"error": "invalid JSON"})

        if path.startswith("/v1/chat/completions"):
            model = request.get("model", "test-model")
            self._json(
                200,
                {
                    "id": "chatcmpl-stub",
                    "object": "chat.completion",
                    "model": model,
                    "choices": [
                        {
                            "index": 0,
                            "message": {"role": "assistant", "content": "stub reply"},
                            "finish_reason": "stop",
                        }
                    ],
                    "usage": {"prompt_tokens": 7, "completion_tokens": 2, "total_tokens": 9},
                },
            )
        elif path.startswith("/v1/responses"):
            self._json(200, {"id": "resp-stub", "output": [{"content": "stub reply"}], "usage": {}})
        elif path.startswith("/v1beta/models"):
            self._json(200, {"candidates": [{"content": {"parts": [{"text": "stub reply"}]}}]})
        else:
            self._json(404, {"error": "unknown path"})


if __name__ == "__main__":
    HTTPServer(("127.0.0.1", PORT), Handler).serve_forever()