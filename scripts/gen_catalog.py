#!/usr/bin/env python3
"""Generate the BANU MUSIC demo catalog.

Single source of truth: data/catalog.json
It is compiled into BOTH apps: banu.exe embeds it with include_str!, and the
Gradle build copies it into the APK's assets. One file, two platforms.

Everything here is original/generated metadata + generated audio, so there are
no licensing problems. Swap in a licensed catalog via the Connector API.
"""
import json, random, os, hashlib

random.seed(20261207)
OUT = os.path.join(os.path.dirname(__file__), "..", "data", "catalog.json")
DEMO_DIR = os.path.join(os.path.dirname(__file__), "..", "media", "demo")

GENRES = [
    ("Bollywood", "Hindi"), ("Punjabi Pop", "Punjabi"), ("Indie Hindi", "Hindi"),
    ("Tamil Melody", "Tamil"), ("Telugu Beat", "Telugu"), ("Bengali Folk", "Bengali"),
    ("Lo-Fi", "Hindi"), ("EDM", "English"), ("Pop", "English"), ("Hip-Hop", "English"),
    ("R&B", "English"), ("Chill Guitar", "English"),
]

FIRST = ["Neon","Arjun","Mira","Kabir","Rhea","Zoya","Dev","Nova","Ishaan","Tara","Aryan",
         "Sana","Vihaan","Anaya","Rohan","Kiara","Samar","Diya","Aditya","Naina","Yuvraj",
         "Luna","Karan","Sara","Veer","Maya","Om","Ira","Rishabh","Tanvi"]
LAST = ["Mehra","Kapoor","Rao","Singh","Iyer","Nair","Chowdhury","Bose","Malhotra","Sharma",
        "Verma","Das","Pillai","Khan","Joshi","Reddy","Thomas","Gupta","Bhatia","Sinha"]

TITLE_A = ["Midnight","Neon","Golden","Silent","Electric","Paper","Velvet","Broken","Crimson",
           "Endless","Faded","Chasing","Slow","Wild","Parallel","Hollow","Liquid","Distant"]
TITLE_B = ["Monsoon","Skyline","Heartbeat","Garden","Highway","Letters","Rooftop","Mirage",
           "Echoes","Fever","Lullaby","Traffic","Satellite","Summer","Mirrors","Rivers",
           "Static","Horizon","Winter","Fireflies"]

DEMO_HUES = [268, 330, 12, 190, 45, 300, 160, 220, 280, 100, 350, 205]


def hue_for(name):
    return int(hashlib.md5(name.encode()).hexdigest()[:4], 16) % 360


def slug(s):
    return "".join(c.lower() if c.isalnum() else "_" for c in s).strip("_")


def main():
    artists, albums, tracks = [], [], []

    # 48 artists spread over genres/languages
    for i in range(48):
        genre, lang = GENRES[i % len(GENRES)]
        name = f"{FIRST[i % len(FIRST)]} {LAST[(i * 7) % len(LAST)]}"
        if i % 5 == 0:
            name = f"{FIRST[(i*3) % len(FIRST)]}"
        artists.append({
            "id": f"ar{i+1:03d}",
            "name": name,
            "monthlyListeners": random.randint(120_000, 48_000_000),
            "genres": [genre],
            "language": lang,
        })

    # 64 albums, 2 artists each? no: one artist per album, several albums per artist
    ai = 0
    for a in range(64):
        ar = artists[ai % len(artists)]
        ai += 1
        genre, lang = GENRES[a % len(GENRES)]
        title = f"{TITLE_A[a % len(TITLE_A)]} {TITLE_B[(a * 5) % len(TITLE_B)]}"
        albums.append({
            "id": f"al{a+1:03d}",
            "title": title,
            "artistId": ar["id"],
            "artist": ar["name"],
            "year": random.randint(2016, 2025),
            "genre": genre,
            "language": lang,
            "trackIds": [],
        })

    # ~260 tracks, 3-6 per album
    tid = 0
    for alb in albums:
        n = random.randint(3, 6)
        for k in range(n):
            tid += 1
            used = {t["title"] for t in tracks}
            for _ in range(20):
                title = f"{TITLE_A[random.randrange(len(TITLE_A))]} {TITLE_B[random.randrange(len(TITLE_B))]}"
                if title not in used:
                    break
            ar = next(x for x in artists if x["id"] == alb["artistId"])
            tracks.append({
                "id": f"tr{tid:04d}",
                "title": title,
                "artistId": ar["id"],
                "artist": ar["name"],
                "albumId": alb["id"],
                "album": alb["title"],
                "durationMs": random.randint(118_000, 322_000),
                "genre": alb["genre"],
                "language": alb["language"],
                "year": alb["year"],
                "trackNo": k + 1,
                "explicit": random.random() < 0.08,
                "popularity": random.randint(8, 100),
                "audio": None,
            })
            alb["trackIds"].append(tracks[-1]["id"])

    # Attach generated demo audio to the most popular track of each genre.
    os.makedirs(DEMO_DIR, exist_ok=True)
    seen = set()
    picked = []
    for t in sorted(tracks, key=lambda x: -x["popularity"]):
        if t["genre"] in seen:
            continue
        seen.add(t["genre"])
        picked.append(t)
    mapping = {}
    for i, t in enumerate(picked[:12]):
        fname = f"demo{i+1:02d}.wav"
        path = os.path.join(DEMO_DIR, fname)
        if os.path.exists(path):
            t["audio"] = f"/media/demo/{fname}"
            t["durationMs"] = 18000
            mapping[t["id"]] = i
    # map genre -> demo file so the UI can always play something
    genre_demo = {}
    for i, t in enumerate(picked[:12]):
        genre_demo[t["genre"]] = f"/media/demo/demo{i+1:02d}.wav"

    data = {
        "version": 1,
        "generated": "2026-12-07",
        "artists": artists,
        "albums": albums,
        "tracks": tracks,
        "genreDemo": genre_demo,
    }
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
    print(f"catalog: {len(tracks)} tracks, {len(albums)} albums, {len(artists)} artists")
    print("demo audio:", len(mapping))
    with open(os.path.join(os.path.dirname(__file__), "..", "data", "genre_demo.json"), "w") as f:
        json.dump(genre_demo, f, indent=2)


if __name__ == "__main__":
    main()
