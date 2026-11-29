#!/usr/bin/env python3
"""Makes the feed's content: public/feed.json and public/img/*.jpg.

Everything is invented here: the stores, the products, the prices, and the
pictures, which ffmpeg draws from its own generators (gradients, fractals,
cellular automata) so that they weigh what photographs weigh without being
anyone's. Run by hand; the app only reads what this left.
"""
import json, os, random, subprocess

here = os.path.dirname(os.path.abspath(__file__))
img = os.path.join(here, "public", "img")
os.makedirs(img, exist_ok=True)
rnd = random.Random(20261112)

HUES = ["#ff5f6d", "#ffc371", "#24c6dc", "#514a9d", "#7CFFCB", "#ff2d92", "#ff9f0a", "#0a84ff", "#34c759", "#af52de", "#111827", "#f5f5f4"]


def ff(args, out):
    if not os.path.exists(out):
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args, "-frames:v", "1", "-q:v", "5", out], check=True)


def picture(name, w, h, kind, seed):
    r = random.Random(seed)
    c = r.sample(HUES, 4)
    out = os.path.join(img, name)
    if kind == 0:
        src = "gradients=size=%dx%d:c0=%s:c1=%s:c2=%s:c3=%s:nb_colors=4:seed=%d:type=%s" % (w, h, *c, seed, r.choice(["linear", "radial", "circular", "spiral"]))
        ff(["-f", "lavfi", "-i", src, "-vf", "noise=alls=6:allf=t"], out)
    elif kind == 1:
        src = "mandelbrot=size=%dx%d:start_scale=%f:start_x=%f:start_y=%f:maxiter=300:inner=convergence" % (w, h, r.uniform(0.02, 0.6), r.uniform(-0.9, -0.5), r.uniform(-0.3, 0.3))
        ff(["-f", "lavfi", "-i", src, "-vf", "hue=h=%d:s=%f" % (r.randrange(360), r.uniform(0.5, 1.2))], out)
    else:
        src = "cellauto=size=%dx%d:rule=%d:seed=%d" % (w // 4, h // 4, r.choice([30, 90, 110, 150, 182]), seed)
        ff(["-f", "lavfi", "-i", src, "-ss", "2", "-vf", "scale=%d:%d:flags=neighbor,colorize=hue=%d:saturation=0.6:lightness=0.55" % (w, h, r.randrange(360))], out)
    return "img/" + name


FIRST = ["North", "Slow", "Paper", "Salt", "Little", "Common", "Field", "Juniper", "Quiet", "Copper", "Moss", "Honest", "Lark", "Tidal", "Ember", "Plain"]
SECOND = ["Goods", "Supply", "Studio", "Atelier", "House", "Works", "Pantry", "Thread", "Kiln", "Garden", "Lab", "Trading Co."]
THINGS = {
    "Beauty": ["Overnight Recovery Cream", "Daily Moisturiser", "Cherry Gift Set", "Gentle Cleanser", "Glow Discovery Set", "Night Serum", "Tinted Balm", "Clay Mask"],
    "Women": ["Ribbed Cardigan", "Willow Blouse", "Cowl Sweater", "Warm-Up Jacket", "Knit Hoodie", "Wide Trouser", "Linen Dress", "Crew Tee"],
    "Men": ["Rugby Shirt", "Work Jacket", "Selvedge Jean", "Merino Crew", "Canvas Sneaker", "Field Cap", "Oxford Shirt", "Fleece Vest"],
    "Home": ["Pendant Light", "Stoneware Mug", "Linen Throw", "Oak Tray", "Soy Candle", "Wool Rug", "Brass Hook", "Glass Carafe"],
    "Fitness & nutrition": ["Plant Protein", "Yoga Mat", "Steel Bottle", "Resistance Bands", "Electrolyte Mix", "Foam Roller", "Jump Rope", "Kettlebell"],
    "Baby & toddler": ["Muslin Swaddle", "Wooden Rattle", "Soft Romper", "Stacking Cups", "Sleep Sack", "Bib Set", "Board Book", "Teether"],
    "Sporting goods": ["Trail Sunglasses", "Camp Chair", "Dry Bag", "Headlamp", "Climbing Chalk", "Bike Bell", "Rain Shell", "Trekking Poles"],
    "Food & drinks": ["Loose Leaf Tea", "Hot Sauce Trio", "Dark Chocolate", "Cold Brew Kit", "Olive Oil", "Granola", "Chilli Crisp", "Matcha Tin"],
    "Toys & games": ["Rubber Duck", "Marble Run", "Card Game", "Wooden Blocks", "Kite", "Puzzle 1000", "Yo-Yo", "Dice Set"],
    "Pet supplies": ["Leather Collar", "Rope Toy", "Travel Bowl", "Dog Bandana", "Cat Wand", "Treat Pouch", "Pet Bed", "Lead"],
}
TILES = ["#f4607a", "#d0021b", "#3b1d3f", "#3a3a45", "#44444c", "#c96a3c", "#f85a3e", "#0b5bd3", "#e0352b", "#7fa8d6"]

n = 0
def pic(w, h, kind=None):
    global n
    n += 1
    return picture("p%03d.jpg" % n, w, h, rnd.randrange(3) if kind is None else kind, 1000 + n)

names = []
while len(names) < 16:
    s = rnd.choice(FIRST) + " " + rnd.choice(SECOND)
    if s not in names:
        names.append(s)

cats = list(THINGS)
stores = []
for i, name in enumerate(names):
    stores.append({"id": "s%d" % i, "name": name, "rating": round(rnd.uniform(4.2, 4.9), 1), "reviews": rnd.choice(["2.1K", "8.4K", "36.3K", "119.6K", "425.8K", "912", "14.2K"]), "cover": pic(640, 800), "logo": pic(96, 96, 0), "deal": rnd.random() < 0.6})

products = []
for ci, cat in enumerate(cats):
    for ti, thing in enumerate(THINGS[cat]):
        price = rnd.choice([12, 18, 24, 29, 36, 48, 56, 60, 79, 88, 120, 180]) - rnd.choice([0.01, 0.05, 0])
        products.append({"id": "p%d" % len(products), "name": thing, "category": cat, "store": stores[(ci * 3 + ti) % len(stores)]["id"], "price": round(price, 2), "was": round(price * 1.25, 2) if rnd.random() < 0.3 else 0, "rating": round(rnd.uniform(3.9, 5.0), 1), "img": pic(480, 480)})

feed = {
    "heroes": [
        {"title": "Find the perfect gifts", "line": "Show them how well you know them.", "img": pic(1600, 640, 0)},
        {"title": "The slow winter edit", "line": "Wool, wax and warm light.", "img": pic(1600, 640, 1)},
        {"title": "Small makers, big ideas", "line": "Sixteen stores worth knowing.", "img": pic(1600, 640, 0)},
    ],
    "categories": [{"name": c, "color": TILES[i], "img": products[i * 8]["img"]} for i, c in enumerate(cats)],
    "stores": stores,
    "products": products,
    "edits": [{"title": t, "img": pic(640, 800)} for t in ["Seasonal statement coats", "How to style: rugby shirts", "Barely-there beauty", "Plug-in pendant lighting", "The camp kitchen", "Desk, but calmer"]],
}
json.dump(feed, open(os.path.join(here, "public", "feed.json"), "w"), separators=(",", ":"))
total = sum(os.path.getsize(os.path.join(img, f)) for f in os.listdir(img))
print(len(stores), "stores,", len(products), "products,", n, "pictures,", total // 1024, "KB of pictures")
