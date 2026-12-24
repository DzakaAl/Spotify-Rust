#!/usr/bin/env python3
"""Web API tiruan dengan data buatan. Mencetak alamatnya, lalu melayani sampai dihentikan."""
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

liked, expired_once, created = set(), [], []
phone = {"active": False, "track": 4, "playing": True, "volume": 60}


def track(n, title="Lagu nomor"):
    return {"uri": f"spotify:track:{n:022}", "name": f"{title} {n}", "duration_ms": 150000 + n * 1000,
            "artists": [artist(n % 9)], "album": album(n % 12)}


def artist(n):
    return {"uri": f"spotify:artist:{n:022}", "name": f"Artis {n}", "images": []}


def album(n):
    return {"uri": f"spotify:album:{n:022}", "name": f"Album {n}", "images": [], "artists": [artist(n % 9)],
            "release_date": f"{2019 + n % 8}-01-02", "total_tracks": 12}


def playlist(n):
    return {"uri": f"spotify:playlist:{n:022}", "name": f"Playlist {n}", "images": [], "public": n % 3 == 0,
            "description": "Lagu pilihan &amp; favorit", "items": {"total": 120},
            "owner": {"id": "uji" if n % 2 else "lain", "display_name": "Pengguna Uji" if n % 2 else "Orang Lain"}}


def page(total, query, make):
    offset, limit = int(query.get("offset", 0)), int(query["limit"])
    items = [make(n) for n in range(offset + 1, min(offset + limit, total) + 1)]
    return {"items": items, "total": total, "next": "ada" if offset + limit < total else None}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def reply(self, body, code=200):
        data = b"" if body is None else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def lyrics(self, query):
        """LRCLIB tiruan: jenis jawabannya menurut nomor lagu."""
        if os.environ.get("TIRUAN_CATAT"):
            with open(os.environ["TIRUAN_CATAT"], "a") as log:
                log.write(json.dumps({"query": query, "headers": dict(self.headers)}) + "\n")
        n = int(query["track_name"].split()[-1])
        if n == 3:
            return self.reply({"statusCode": 404}, 404)
        if n == 4:
            return self.reply({}, 500)
        lines = [f"Baris lirik ke-{i} dari lagu buatan" + " yang cukup panjang untuk turun baris" * (i % 4 == 0)
                 for i in range(1, 41)]
        synced = "\n".join(f"[{i * 5 // 60:02}:{i * 5 % 60:02}.00]{line}" for i, line in enumerate(lines))
        self.reply({"instrumental": n == 5, "plainLyrics": "\n".join(lines),
                    "syncedLyrics": None if n == 2 else synced})

    def word_timed(self):
        lines = "".join(
            f'<p begin="{i * 5}.0">' + " ".join(f'<span begin="{i * 5 + w * 0.7:.2f}">{word}</span>' for w, word in enumerate(["Kata", "tepat", "waktu", f"ke-{i}"])) + "</p>"
            for i in range(1, 30))
        data = f"<tt><body><div>{lines}</div></body></tt>".encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def serve(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length).decode()
        url = urlsplit(self.path)
        query = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = url.path.removeprefix("/v1")
        if path == "/api/token":
            form = parse_qs(body)
            ok = form["grant_type"] == ["refresh_token"] or {"code", "code_verifier", "redirect_uri"} <= form.keys()
            token = {"access_token": "akses", "refresh_token": "segar", "expires_in": 3600}
            return self.reply(token if ok else {}, 200 if ok else 400)
        if path.endswith(".ttml"):
            # AMLL tiruan: hanya lagu nomor 6 yang punya waktu per kata.
            return self.word_timed() if int(path[-27:-5]) == 6 else self.reply({}, 404)
        if path == "/v2/lyrics/get":
            # LyricsPlus tiruan: hanya lagu nomor 7.
            if int(query["title"].split()[-1]) != 7:
                return self.reply({}, 404)
            return self.reply({"type": "Word", "metadata": {"title": query["title"]}, "lyrics": [
                {"syllabus": [{"time": i * 5000 + w * 700, "text": word} for w, word in
                              enumerate(["Dari ", "Lyrics", "Plus ", f"ke-{i}"])]} for i in range(1, 30)]})
        if path == "/api/get":
            return self.lyrics(query)
        # Permintaan pertama ditolak sekali untuk menguji pembaruan token.
        if self.headers.get("Authorization") != "Bearer akses" or not expired_once:
            expired_once.append(1)
            return self.reply({}, 401)
        if path == "/me":
            return self.reply({"display_name": "Pengguna Uji", "id": "uji", "images": []})
        if path == "/me/playlists" and self.command == "POST":
            uri = f"spotify:playlist:baru{len(created):018}"
            created.insert(0, {"uri": uri, "name": json.loads(body)["name"], "images": [], "owner": {"id": "uji"}, "songs": []})
            return self.reply(created[0], 201)
        for entry in created:
            if path == f"/playlists/{entry['uri'].split(':')[2]}/items":
                change = json.loads(body) if body else {}
                if self.command == "POST":
                    entry["songs"] += change["uris"]
                elif self.command == "DELETE":
                    gone = [item["uri"] for item in change["items"]]
                    entry["songs"] = [uri for uri in entry["songs"] if uri not in gone]
                else:
                    return self.reply({"items": [{"item": track(1)} for _ in entry["songs"]], "next": None})
                return self.reply({"snapshot_id": "a"})
        if path == "/me/playlists":
            offset = int(query["offset"])
            result = page(60, query, playlist)
            result["items"] = (created if offset == 0 else []) + result["items"]
            return self.reply(result)
        if path in ("/me/tracks", "/me/top/tracks"):
            return self.reply(page(120, query, lambda n: {"track": track(n)} if path == "/me/tracks" else track(n)))
        if path == "/me/top/artists":
            return self.reply(page(10, query, artist))
        kind, _, rest = path[1:].partition("/")
        number = int(rest[:22]) if rest[:22].isdigit() else 1
        if kind == "artists":
            return self.reply(page(12, query, album) if rest.endswith("/albums") else artist(number))
        if kind == "albums":
            return self.reply(page(12, query, track) if rest.endswith("/tracks") else album(number))
        if kind == "playlists" and "/" not in rest and "terkunci" not in rest:
            return self.reply(playlist(number))
        if path.startswith("/playlists/"):
            if "terkunci" in path:
                return self.reply({}, 404)
            return self.reply(page(120, query, lambda n: {"item": track(n), "added_at": f"2026-{n % 12 + 1:02}-{n % 28 + 1:02}T00:00:00Z"}))
        if path == "/search":
            query.setdefault("offset", 0)
            makers = {"track": lambda n: track(n, query["q"]), "artist": artist, "album": album, "playlist": playlist}
            return self.reply({kind + "s": page(40, query, makers[kind]) for kind in query["type"].split(",")})
        if path == "/me/library/contains":
            return self.reply([query["uris"] in liked])
        if path == "/me/library":
            (liked.add if self.command == "PUT" else liked.discard)(query["uris"])
            return self.reply(None)
        if path == "/me/player/recently-played":
            if "UJI_TANPA_RIWAYAT" in os.environ:
                return self.reply({}, 403)
            return self.reply({"items": [{"track": track(n % 5 + 1), "played_at": ""} for n in range(20)]})
        device = {"id": "hp", "name": "HP Uji", "is_active": phone["active"], "is_restricted": False, "volume_percent": phone["volume"]}
        if path == "/me/player/devices":
            return self.reply({"devices": [device, {"id": "tv", "name": "TV", "is_restricted": True}]})
        if path == "/me/player/queue" and self.command == "GET":
            return self.reply({"queue": [track(phone["track"] + n) for n in range(1, 6)]})
        if path == "/me/player":
            if self.command == "PUT":
                phone["active"] = json.loads(body)["device_ids"] == ["hp"]
            elif phone["active"]:
                return self.reply({"device": device, "item": track(phone["track"]), "is_playing": phone["playing"],
                                   "progress_ms": 30000, "shuffle_state": False, "repeat_state": "off", "actions": {"disallows": {}}})
            return self.reply(None)
        if path.startswith("/me/player/") and phone["active"]:
            action = path.rpartition("/")[2]
            if action in ("play", "pause"):
                phone["playing"] = action == "play"
                if body:
                    phone["track"] = int(json.loads(body).get("uris", ["a:1"])[0].split(":")[-1])
            elif action == "volume":
                phone["volume"] = int(query["volume_percent"])
            return self.reply(None)
        self.reply({}, 404)

    do_GET = do_POST = do_PUT = do_DELETE = serve


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
print(f"http://127.0.0.1:{server.server_port}", flush=True)
server.serve_forever()
