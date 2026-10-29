"""One TCP connection from a WSL distro to this Windows host's loopback, over
stdio: `python.exe -u wsl_forward.py <host> <port>`, run per connection by
`socat ... EXEC:` inside the distro through WSL interop (the gateway of
cloud/server/src/fake_hetzner_wsl.sh). Nothing listens on a Windows address
other than 127.0.0.1, so no firewall rule or prompt is involved.

Standard library only.
"""
import os
import socket
import sys
import threading


def main():
    if os.name == "nt":
        import msvcrt  # noqa: PLC0415
        msvcrt.setmode(0, os.O_BINARY)
        msvcrt.setmode(1, os.O_BINARY)
    s = socket.create_connection((sys.argv[1], int(sys.argv[2])), timeout=10)
    s.settimeout(None)

    def up():
        try:
            while True:
                b = os.read(0, 65536)
                if not b:
                    break
                s.sendall(b)
        except OSError:
            pass
        try:
            s.shutdown(socket.SHUT_WR)
        except OSError:
            pass

    threading.Thread(target=up, daemon=True).start()
    try:
        while True:
            b = s.recv(65536)
            if not b:
                break
            view = memoryview(b)
            while view:
                n = os.write(1, view)
                view = view[n:]
    except OSError:
        pass
    finally:
        s.close()


if __name__ == "__main__":
    main()
