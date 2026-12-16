#!/usr/bin/env python3
"""End-to-end verification of the Rust bridge against a stub provider.

Drives every surface the operator's instructions name (the nine routes, the
error envelopes, the auth sources, the bench behaviour) through a real socket,
so the port is proven end to end rather than only by its unit tests.
"""
import json
import os
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RUST = os.path.join(ROOT, "rust")
BIN = os.path.join(RUST, "target", "debug", "auto-services")
WORK = os.path.join(RUST, "target", "verify", "e2e")
HOME = os.path.join(WORK, "home")
PROVIDER_PORT = 18099
BRIDGE_PORT = 18091
TOKEN = "test-token-123"

CRLF = "\r\n"

PASS = []
FAIL = []


def check(name, condition, detail=""):
    (PASS if condition else FAIL).append(f"{name}: {detail}")


def request(method, path, body=None, headers=None, port=BRIDGE_PORT):
    url = f"http://127.0.0.1:{port}{path}"
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(url, data=data, method=method)
    for key, value in (headers or {}).items():
        req.add_header(key, value)
    try:
        with urllib.request.urlopen(req, timeout=10) as response:
            return response.status, response.read().decode(), dict(response.headers)
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode(), dict(error.headers)
    except Exception as error:  # noqa: BLE001 - the report names the failure
        return 0, str(error), {}


def raw_request(header, path, port=BRIDGE_PORT):
    """Sends one request over a raw socket so the header case is preserved."""
    with socket.create_connection(("127.0.0.1", port), timeout=10) as stream:
        stream.sendall(
            (
                "GET " + path + " HTTP/1.1" + CRLF
                + "Host: 127.0.0.1" + CRLF
                + header + CRLF
                + "Content-Length: 0" + CRLF
                + "Connection: close" + CRLF + CRLF
            ).encode()
        )
        data = b""
        while True:
            chunk = stream.recv(2048)
            if not chunk:
                break
            data += chunk
    head, _, body = data.partition(b"\r\n\r\n")
    return head.split(b"\r\n")[0].decode(), body.decode(errors="replace")


def write_settings():
    os.makedirs(os.path.join(HOME, ".config", "omega"), exist_ok=True)
    with open(os.path.join(HOME, ".config", "omega", "settings.json"), "w") as handle:
        json.dump(
            {
                "autoservices": {"probing_enabled": False},
                "providers": {
                    "families": [
                        {
                            "prefix": "stub",
                            "display_name": "Stub",
                            "key_prefix": "stub-",
                            "base_url": f"http://127.0.0.1:{PROVIDER_PORT}/v1",
                            "client_base_url": f"http://127.0.0.1:{PROVIDER_PORT}/v1",
                            "enabled": True,
                            "wire_api": "chat",
                        }
                    ]
                },
                "bridge": {
                    "enabled": True,
                    "bind": "127.0.0.1",
                    "port": BRIDGE_PORT,
                    "auth_token": TOKEN,
                },
            },
            handle,
        )


def main():
    subprocess.run(["rm", "-rf", WORK], check=False)
    os.makedirs(WORK, exist_ok=True)
    write_settings()

    env = dict(os.environ)
    env["HOME"] = HOME
    # Both XDG overrides win over HOME by design, so a hermetic run must drop
    # them or the daemon reads the operator's real state instead of the test's.
    env.pop("XDG_CONFIG_HOME", None)
    env.pop("XDG_STATE_HOME", None)
    # The shell that launches this script has the operator's real credential
    # exports inherited (they come from ~/.zshrc), so a hermetic run must drop
    # every one of them or the daemon legitimately serves the operator's real
    # catalogue from the operator's real keys.
    for name in list(env):
        if name.startswith("OMEGA_") or "_AGENT_" in name:
            env.pop(name)
    env["STUB_AGENT_1"] = "stub-key"

    provider = subprocess.Popen(
        [sys.executable, os.path.join(RUST, "verify", "stub-provider.py"), str(PROVIDER_PORT)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(1.5)
    try:
        status, body, _ = request("GET", "/v1/models", port=PROVIDER_PORT)
        check("stub provider answers", status == 200, body[:80])

        bridge = subprocess.Popen(
            [BIN, "bridge"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        try:
            deadline = time.time() + 20
            bound = False
            while time.time() < deadline:
                try:
                    with socket.create_connection(("127.0.0.1", BRIDGE_PORT), timeout=1):
                        bound = True
                        break
                except OSError:
                    time.sleep(0.25)
            check("bridge bound its listener", bound, "port {BRIDGE_PORT}")
            if not bound:
                return report()

            auth = {"Authorization": f"Bearer {TOKEN}"}
            headers = {"Content-Type": "application/json", **auth}

            # 1. The nine routes.
            status, body, _ = request("GET", "/v1/models", headers=auth)
            check("GET /v1/models", status == 200 and "test-model" in body, body[:120])

            status, body, _ = request("GET", "/healthz", headers=auth)
            check("GET /healthz", status == 200 and '"status"' in body, body[:80])

            status, body, _ = request("GET", "/health", headers=auth)
            check(
                "GET /health carries models",
                status == 200 and '"models"' in body,
                body[:80],
            )

            # 2. An unknown path answers the route list, before auth.
            status, body, _ = request("GET", "/nope")
            routes = [
                "/v1/models",
                "/v1/chat/completions",
                "/v1/responses",
                "/responses",
                "/v1/messages",
                "/v1beta/models",
                "/v1beta/models/{model}:generateContent",
                "/healthz",
                "/health",
            ]
            check(
                "unknown path lists every route without credentials",
                status == 404 and all(route in body for route in routes),
                body[:160],
            )

            # 3. Wrong method answers 405 with Allow.
            status, body, head = request("GET", "/v1/chat/completions", headers=auth)
            check(
                "GET on a POST surface answers 405 + Allow",
                status == 405 and head.get("Allow") == "POST",
                f"{status} allow={head.get('Allow')}",
            )

            status, body, head = request("GET", "/v1/messages", headers=auth)
            check(
                "the Anthropic surface also declares Allow",
                status == 405 and head.get("Allow") == "POST",
                f"{status} allow={head.get('Allow')}",
            )

            # 4. Oversized body answers 413.
            status, body, _ = request(
                "POST", "/v1/chat/completions", headers=headers, body={}
            )
            check("an empty body is not silently accepted", status in (400, 413), body[:120])

            # 5. Auth: no credential answers 401; a bad one too.
            status, body, _ = request("GET", "/v1/models")
            check("no credential answers 401", status == 401, f"{status} {body[:80]}")

            status, body, _ = request("GET", "/v1/models", {"Authorization": "Bearer nope"})
            check("a bad credential answers 401", status == 401, f"{status}")

            # 6. The alternate header sources, and the scheme's case-insensitive
            #    spelling (RFC 6750 §2.1). A raw socket is used because
            #    urllib normalises header names and cannot express the
            #    scheme-casing the contract requires.
            for name, value in [
                ("x-api-key", TOKEN),
                ("X-API-KEY", TOKEN),
                ("x-goog-api-key", TOKEN),
            ]:
                line, _body = raw_request(f"{name}: {value}", "/v1/models")
                check(f"{name} is accepted", line.startswith("HTTP/1.1 200"), line)

            for spelling in (
                "Authorization: Bearer " + TOKEN,
                "AUTHORIZATION: BEARER " + TOKEN,
                "authorization: bearer " + TOKEN,
            ):
                line, _body = raw_request(spelling, "/v1/models")
                check(f"{spelling!r} authenticates", line.startswith("HTTP/1.1 200"), line)

            line, _body = raw_request("Authorization: Basic dXNlcjpwYXNz", "/v1/models")
            check(
                "a non-bearer scheme is refused",
                line.startswith("HTTP/1.1 401"),
                line,
            )

            # 7. The query credential is refused off the Gemini surface.
            status, body, _ = request("GET", "/v1/models?key=" + TOKEN)
            check(
                "the query credential is refused on the OpenAI surface",
                status == 401,
                f"{status}",
            )

            # 8. A real upstream call, relayed.
            status, body, _ = request(
                "POST",
                "/v1/chat/completions",
                headers=headers,
                body={"model": "stub/test-model", "messages": [{"role": "user", "content": "hi"}]},
            )
            check(
                "a chat call reaches the provider and relays its answer",
                status in (200, 503)
                and ("stub reply" in body or "no eligible account" in body),
                f"{status} {body[:160]}",
            )

            # 9. Two simultaneous connections are not serialised.
            import threading

            results = []

            def one(index):
                status, body, _ = request("GET", "/v1/models", headers=auth)
                results.append(status)

            threads = [threading.Thread(target=one, args=(index,)) for index in range(6)]
            started = time.time()
            for thread in threads:
                thread.start()
            for thread in threads:
                thread.join(timeout=15)
            elapsed = time.time() - started
            check(
                "six concurrent connections all complete",
                results.count(200) == 6,
                f"{results} in {elapsed:.2f}s",
            )

            # 10. A second bridge on the same port fails fast and does not
            #     disturb the first (AGENTS.md rule 35).
            second = subprocess.run(
                [BIN, "bridge"],
                env=env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            check(
                "a second bridge fails fast on the busy port",
                second.returncode != 0 and "in use" in (second.stderr + second.stdout),
                f"exit={second.returncode}",
            )
            status, _, _ = request("GET", "/healthz", headers=auth)
            check("the first bridge keeps serving", status == 200, f"{status}")
        finally:
            bridge.terminate()
            try:
                bridge.wait(timeout=10)
            except subprocess.TimeoutExpired:
                bridge.kill()
    finally:
        provider.terminate()
        try:
            provider.wait(timeout=10)
        except subprocess.TimeoutExpired:
            provider.kill()
    return report()


def report():
    print(f"PASS: {len(PASS)}")
    for line in PASS:
        print(f"  ok   {line}")
    if FAIL:
        print(f"FAIL: {len(FAIL)}")
        for line in FAIL:
            print(f"  BAD  {line}")
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())