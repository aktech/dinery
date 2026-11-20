"""A stand-in upstream API for the credential step: an HTTPS server that
answers every request with 200 and logs, one JSON line per request, the
Host and Authorization headers it received. The step then checks that the
real credential value arrived here and that the sandbox only ever held a
placeholder.

    python3 -I fake-upstream.py ADDR PORT CERT KEY LOG
"""

import http.server
import json
import ssl
import sys


def main() -> None:
    addr, port, cert, key, log = sys.argv[1:6]

    class Handler(http.server.BaseHTTPRequestHandler):
        def answer(self) -> None:
            with open(log, "a", encoding="utf-8") as f:
                f.write(
                    json.dumps(
                        {
                            "method": self.command,
                            "host": self.headers.get("Host", ""),
                            "path": self.path,
                            "authorization": self.headers.get("Authorization", ""),
                        }
                    )
                    + "\n"
                )
            body = b"fake upstream ok\n"
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        do_GET = answer
        do_POST = answer

        def log_message(self, *args) -> None:  # noqa: ANN002
            pass

    server = http.server.ThreadingHTTPServer((addr, int(port)), Handler)
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)
    server.socket = ctx.wrap_socket(server.socket, server_side=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
