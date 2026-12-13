#!/usr/bin/env python3
"""Soloist tiruan dengan lagu buatan, untuk mencoba UI tanpa akun.

TIRUAN_MODE=belum-login tidak pernah login, memutar langsung memutar lagu, dan
berhenti membuat lagu berhenti sendiri pada percobaan pertama. TIRUAN_MODE=ditolak
mencatat penolakan login seperti Soloist asli.
"""
import base64, hashlib, json, os, select, signal, socket, struct, sys, time

mode = os.environ.get("TIRUAN_MODE", "")
args = sys.argv[1:]
data = args[args.index("--data-dir") + 1]
if args[0] == "setup-api-key":
    os.makedirs(f"{data}/credentials", exist_ok=True)
    open(f"{data}/credentials/api_key", "w").write(sys.stdin.read())
    sys.exit(0)
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))


def entity(n):
    return {
        "uri": f"spotify:track:{n:022}",
        "entity_type": "track",
        "decorations": {
            "identity": {"name": f"Lagu nomor {n}"},
            "parent": {"entity": {"decorations": {"identity": {"name": f"Album {n}"}}}},
            "creators": [{"entity": {"decorations": {"identity": {"name": f"Artis {n}"}}}}],
            "playback": {"duration_ms": 200000},
        },
    }


server = socket.create_server(("127.0.0.1", 0))
open(f"{data}/ws.port", "w").write(str(server.getsockname()[1]))
client, _ = server.accept()
request = client.recv(4096).decode()
key = next(l.split(": ")[1] for l in request.split("\r\n") if l.lower().startswith("sec-websocket-key"))
accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest())
client.sendall(b"HTTP/1.1 101 OK\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")


def send(kind, **fields):
    body = json.dumps({"type": kind, **fields}).encode()
    size = bytes([len(body)]) if len(body) < 126 else b"\x7e" + struct.pack(">H", len(body))
    client.sendall(b"\x81" + size + body)


def exact(count):
    body = b""
    while len(body) < count:
        part = client.recv(count - len(body))
        if not part:
            sys.exit(0)
        body += part
    return body


now, status, active, volume, start, failed = 1, "paused", False, 40, (0, 0), False
options = {"shuffle": False, "repeat": "off"}


def position():
    return {"position_ms": start[0], "timestamp_ms": start[1], "speed": 1.0 if status == "playing" else 0.0}


def state():
    actions = ["skip_next", "skip_prev", "seek", "shuffle", "set_repeat"]
    send("playback_state", status=status, item=entity(now), position=position(), volume=volume,
         is_active=active, options=options, available_actions={a: {} for a in actions})


if mode == "memutar":
    status, active, start = "playing", True, (60000, int(time.time() * 1000))
logged_in = mode not in ("belum-login", "ditolak")
if mode == "ditolak":
    print("login failed: make sure the API key is valid", flush=True)
send("auth_state", logged_in=False, is_active=False, device_name="tiruan")
if logged_in:
    time.sleep(1)
    send("auth_state", logged_in=True, is_active=False, device_name="tiruan")
stop_at = None
while True:
    if stop_at and time.time() > stop_at:
        stop_at, status = None, "idle"
        send("playback_changed", status=status)
    if not select.select([client], [], [], 0.1)[0]:
        continue
    head = exact(2)
    size = head[1] & 127
    if size == 126:
        size = struct.unpack(">H", exact(2))[0]
    mask = exact(4)
    body = bytes(b ^ mask[i % 4] for i, b in enumerate(exact(size)))
    if head[0] & 15 == 8:
        sys.exit(0)
    message = json.loads(body)
    command = message["command"]
    print(json.dumps(message), flush=True)
    clock = int(time.time() * 1000)
    if command == "get_state":
        state()
        continue
    if command == "get_queue":
        limit = message.get("limit", 0)
        entries = [{"source": "autoplay", "item": entity(n)} for n in range(now + 1, now + 1 + limit)]
        send("queue_changed", upcoming=entries)
        continue
    send("command_result", command=command)
    if command == "activate":
        active = True
        send("device_changed", is_active=True, device_name="tiruan")
    elif command in ("play", "pause"):
        if "uri" in message:
            tail = message["uri"].split(":")[2]
            now, start = int(tail) if tail.isdigit() else 7, (0, clock)
            send("track_changed", item=entity(now))
        elif command == "play":
            start = (start[0], clock)
        else:
            start = (start[0] + clock - start[1], clock)
        status = "playing" if command == "play" else "paused"
        send("position_sync", position=position())
        send("playback_changed", status=status)
        if mode == "berhenti" and not failed:
            failed, stop_at = True, time.time() + 0.4
    elif command in ("skip_next", "skip_prev"):
        now, start = max(1, now + (1 if command == "skip_next" else -1)), (0, clock)
        send("track_changed", item=entity(now))
        send("queue_changed", upcoming=[{"source": "autoplay", "item": entity(n)} for n in range(now + 1, now + 11)])
    elif command == "seek":
        start = (message["position_ms"], clock)
        send("position_sync", position=position())
    elif command == "set_volume":
        volume = message["volume"]
        send("volume_changed", volume=volume)
    elif command.startswith("set_"):
        if command == "set_shuffle":
            options["shuffle"] = message["enabled"]
        else:
            kind = command.removeprefix("set_repeat_")
            if message["enabled"]:
                options["repeat"] = kind
            elif options["repeat"] == kind:
                options["repeat"] = "off"
        send("options_changed", options=options)
