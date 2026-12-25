"""Every number, figure and table of the tier-list paper, from the study results.

Reads research/results/tiers*.csv and starters_solo*.csv (research/run_paper.sh makes them),
research/results/monotone.csv (research/studies/monotone.js) and the game data in research/data.
Writes research/paper/generated/. Run:  python research/paper/analysis.py
"""
from __future__ import annotations

import glob
import json
import re
from pathlib import Path

import matplotlib
import numpy as np
import pandas as pd

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

import os
HERE = Path(__file__).resolve().parent
GAME = os.environ.get("GAME", "").lower()          # "" is FireRed; GAME=emerald for the replication
RESULTS = HERE.parent / "results" / GAME
OUT = HERE / "generated" / GAME
OUT.mkdir(parents=True, exist_ok=True)
PREFIX = "em" if GAME == "emerald" else ""      # macro names for the second game: \emnfamilies, ...
CONTROL = "(starter twin)"
RNG = np.random.default_rng(20261224)
plt.rcParams.update({
    "font.family": "serif", "font.size": 8, "axes.titlesize": 8, "axes.labelsize": 8,
    "xtick.labelsize": 7, "ytick.labelsize": 7, "legend.fontsize": 7,
    "axes.spines.top": False, "axes.spines.right": False, "pdf.fonttype": 42,
})
GROUP_COLORS = {"leading": "#b03a2e", "middle": "#7f8c8d", "trailing": "#2e86c1"}

# ---------- game data ----------
DATA = sorted(d for d in glob.glob(str(HERE.parent / "data" / "*")) if (GAME in Path(d).name if GAME else True))[0]
battle = json.load(open(Path(DATA) / "battle.json"))
TYPES = battle["types"]
SPECIES = {int(k): v for k, v in battle["species"].items()}
BYNAME = {v["name"]: v for v in SPECIES.values()}
MOVES = {int(k): v for k, v in battle["moves"].items()}
MOVE_BY_NAME = {v["name"]: v for v in MOVES.values()}
CHART = {(a, d): m / 10 for a, d, m in battle["chart"] if a < 18 and d < 18}
TM_MOVES = battle["tmMoves"]


def mult(atk: int, types: list[int]) -> float:
    out = 1.0
    for d in dict.fromkeys(types):
        out *= CHART.get((atk, d), 1.0)
    return out


def types_of(name: str) -> str:
    return "/".join(TYPES[x] for x in dict.fromkeys(BYNAME[name]["types"]))


def tex(s) -> str:
    s = str(s).replace("Rival Terry", "Rival").replace("Champion Terry", "Champion")
    return s.replace("&", r"\&").replace("%", r"\%").replace("♂", r"\male{}").replace("♀", r"\female{}").replace("é", r"\'e")


def macro(name: str, value) -> str:
    return f"\\newcommand{{\\{PREFIX}{name}}}{{{tex(value)}}}\n"


# ---------- results ----------
def runs(pattern: str) -> dict[str, pd.DataFrame]:
    out = {}
    for f in sorted(glob.glob(str(RESULTS / pattern))):
        d = pd.read_csv(f)
        for c in ("became", "moves", "caught", "place", "how"):
            if c in d:
                d[c] = d[c].fillna("")
        out[Path(f).stem] = d
    return out


def variant(stem: str) -> str:
    m = re.match(r"tiers(?:_seed(\d+))?(?:_wins(\d+))?(_tms)?$", stem)
    seed, wins, tms = m.groups()
    return f"seed={seed or 1},wins={wins or 70},tms={bool(tms)}"


tiers = {variant(k): v for k, v in runs("tiers*.csv").items()}
MAIN_SEEDS = sorted(k for k in tiers if k.endswith("wins=70,tms=False"))
main_runs = [tiers[k].assign(seed=k.split(",")[0]) for k in MAIN_SEEDS]
allmain = pd.concat(main_runs, ignore_index=True)
FAMILIES = sorted(f for f in allmain.family.unique() if f != CONTROL)
STARTERS = sorted(allmain.starter.unique())
BATTLES = sorted(allmain.battle.unique())
SEEDS = sorted(allmain.seed.unique())
NB = len(BATTLES)  # main battles after the first, which is fought with the starter alone
print(f"{len(MAIN_SEEDS)} seed streams, {len(FAMILIES)} families, variants: {sorted(tiers)}")


def cube(df: pd.DataFrame, value: str = "saved") -> np.ndarray:
    """[seed, starter, family, battle] array of `value`, 0 where the family isn't available yet."""
    seeds = sorted(df.seed.unique()) if "seed" in df else ["seed=1"]
    d = df if "seed" in df else df.assign(seed="seed=1")
    arr = np.zeros((len(seeds), len(STARTERS), len(FAMILIES) + 1, len(BATTLES)))
    fi = {f: i for i, f in enumerate(FAMILIES + [CONTROL])}
    si, bi, ki = {s: i for i, s in enumerate(STARTERS)}, {b: i for i, b in enumerate(BATTLES)}, {s: i for i, s in enumerate(seeds)}
    for r in d[["seed", "starter", "family", "battle", value]].itertuples(index=False):
        if r.family in fi:
            arr[ki[r.seed], si[r.starter], fi[r.family], bi[r.battle]] = r[4]
    return arr


def score_from(arr: np.ndarray, battles=None) -> pd.Series:
    """Levels saved per battle over the whole game, mean over seeds and starters."""
    b = list(range(len(BATTLES))) if battles is None else battles
    return pd.Series(arr[:, :, :-1, :][..., b].sum(-1).mean((0, 1)) / NB, index=FAMILIES)


S = cube(allmain)                      # saved
avail = cube(allmain.assign(one=1), "one")[0] > 0   # [starter, family, battle] available
main = score_from(S).sort_values(ascending=False)
net_arr = S - S[:, :, -1:, :]          # levels saved beyond a second copy of the starter
net = score_from(np.where(avail[None], net_arr, 0)).reindex(main.index)
there = pd.Series(
    [S[:, :, i, :][:, avail[:, i, :]].mean() for i in range(len(FAMILIES))], index=FAMILIES).reindex(main.index)
first = allmain.groupby("family").from_badges.first()
caught = allmain.groupby("family").caught.first()
place = allmain.groupby("family").place.first()
how = allmain.groupby("family").how.first()
became = allmain.query("battle >= 10").groupby("family").became.agg(lambda s: s[s.astype(bool)].mode().iloc[0] if s.astype(bool).any() else "")
became = became.reindex(FAMILIES).fillna("")
for f in FAMILIES:
    if not became[f]:
        became[f] = allmain[allmain.family == f].became.replace("", np.nan).dropna().iloc[-1] if allmain[allmain.family == f].became.astype(bool).any() else caught[f]
per_starter = pd.DataFrame({s: pd.Series(S[:, i, :-1, :].sum(-1).mean(0) / NB, index=FAMILIES) for i, s in enumerate(STARTERS)}).reindex(main.index)

# ---------- uncertainty: battles, starters and seed streams resampled together ----------
B = 4000
ranks = np.zeros((B, len(FAMILIES)))
nseed = S.shape[0]
for k in range(B):
    bsel = RNG.integers(0, len(BATTLES), len(BATTLES))
    ssel = RNG.integers(0, len(STARTERS), len(STARTERS))
    tot = np.zeros(len(FAMILIES))
    for s in ssel:
        seeds = RNG.integers(0, nseed, len(BATTLES))
        tot += S[seeds, s, :-1, bsel].sum(0)
    ranks[k] = pd.Series(-tot).rank(method="min").values
R = pd.DataFrame(ranks, columns=FAMILIES)[main.index]
rank = pd.Series(np.arange(1, len(main) + 1), index=main.index)
lo, hi = R.quantile(0.05), R.quantile(0.95)
p_top3, p_top5 = (R <= 3).mean(), (R <= 5).mean()
p_bottom10 = (R > len(FAMILIES) - 10).mean()
group = pd.Series("middle", index=main.index)
group[p_top5 >= 0.5] = "leading"
group[p_bottom10 >= 0.5] = "trailing"

# simulation noise on its own: how much do seed streams disagree?
cells = allmain[allmain.family != CONTROL].pivot_table(index=["starter", "family", "battle"], columns="seed", values="pair_need")
cells = cells.dropna()
seed_sd = cells.std(axis=1)
seed_rho = pd.DataFrame({k: score_from(S[[i]]) for i, k in enumerate(SEEDS)}).corr(method="spearman")
rho_min_seed = seed_rho.values[np.triu_indices(len(SEEDS), 1)].min() if len(SEEDS) > 1 else np.nan
starter_rho = per_starter.corr(method="spearman")

# ---------- what the measure is made of ----------
titles = allmain.drop_duplicates("battle").set_index("battle").title
late = [i for i, b in enumerate(BATTLES) if str(titles[b]).startswith(("Elite Four", "Champion"))]
share_late = S[:, :, :-1, :][..., late].sum() / S[:, :, :-1, :].sum()
cens = cube(allmain.assign(c=allmain.solo_need.isna().astype(int)), "c")[0] > 0
share_cens = S[:, :, :-1, :][:, cens[:, :-1, :]].sum() / S[:, :, :-1, :].sum()
control_mean = S[:, :, -1, :].sum(-1).mean() / NB

# ---------- sensitivity ----------
def ranking_of(arr, battles=None):
    return score_from(arr, battles).reindex(main.index)

solo_all = pd.concat([pd.read_csv(f).assign(seed=variant("tiers" + Path(f).stem[len("starters_solo"):]).split(",")[0])
                      for f in glob.glob(str(RESULTS / "starters_solo*.csv")) if "wins" not in f and "tms" not in f])
L = cube(allmain.assign(L=allmain.solo_need.fillna(100)), "L")
variants = {"Main (mean of seeds)": main}
variants["Net of control partner"] = net
variants["Relative (saved / solo level)"] = ranking_of(np.where(L > 0, S / np.maximum(L, 1), 0))
variants["Censored rows dropped"] = ranking_of(np.where(cens[None], 0, S))
variants["Saving capped at 10 levels"] = ranking_of(np.minimum(S, 10))
variants["Before the Elite Four"] = ranking_of(S, [i for i in range(len(BATTLES)) if i not in late])
gym_titles = allmain.drop_duplicates("battle").set_index("battle").title
variants["Gym leaders only"] = ranking_of(S, [i for i, b in enumerate(BATTLES) if str(gym_titles[b]).startswith("Leader")])
for label, key in [("Threshold 50\\%", "seed=1,wins=50,tms=False"), ("Threshold 90\\%", "seed=1,wins=90,tms=False"), ("With TMs", "seed=1,wins=70,tms=True")]:
    if key in tiers:
        variants[label] = score_from(cube(tiers[key])).reindex(main.index)
sens_rows = []
top3 = set(main.index[:3])
for label, sc in variants.items():
    order = sc.sort_values(ascending=False)
    rho = main.corr(sc, method="spearman")
    t10 = len(set(order.index[:10]) & set(main.index[:10]))
    sens_rows.append((label, rho, ", ".join(tex(became[f]) for f in order.index[:3]), t10, len(set(order.index[:3]) & top3)))
robust_top3 = all(r[4] >= 2 for r in sens_rows)

# ---------- the sanity check: best helpers per battle, by family, failures as zero ----------
per_battle = pd.DataFrame(S[:, :, :-1, :].mean((0, 1)), index=FAMILIES, columns=BATTLES)
avail_any = pd.DataFrame(avail[:, :-1, :].any(0), index=FAMILIES, columns=BATTLES)
battle_rows = []
for b in BATTLES:
    col = per_battle[b][avail_any[b]].sort_values(ascending=False)
    top = col.head(3)
    margin = col.iloc[0] - col.iloc[3] if len(col) > 3 else np.nan
    ties = (col >= col.iloc[0] - 1).sum()
    battle_rows.append((b, gym_titles[b], allmain[allmain.battle == b].boss_level.iloc[0], len(col), top, margin, ties))

# ---------- why: opposition, matchups, stats ----------
mb = allmain.drop_duplicates("battle").set_index("battle")
from collections import Counter
MAIN = json.load(open(RESULTS / "main_battles.json"))  # research/studies/battles.js
foes_of = {(s, x["battle"]): battle["trainers"][str(x["id"])]["mons"] for s in MAIN for x in MAIN[s]}
opp_types, opp_move_types = Counter(), Counter()
for s in STARTERS:  # every opposing Pokémon, counted once per starter's playthrough
    for b in BATTLES:
        for m in foes_of[(s, b)]:
            for ty in dict.fromkeys(SPECIES[m["species"]]["types"]):
                opp_types[TYPES[ty]] += 1
            for mv in m["moves"]:
                if MOVES[mv]["power"] > 1:
                    opp_move_types[TYPES[MOVES[mv]["type"]]] += 1
missing_parties = [k for k, v in foes_of.items() if not v]

rows0 = allmain[(allmain.family != CONTROL) & allmain.became.astype(bool)]
def attack_types(moves: str) -> set[int]:
    return {MOVE_BY_NAME[n]["type"] for n in str(moves).split(" / ") if n in MOVE_BY_NAME and MOVE_BY_NAME[n]["power"] > 1}

cell = []
for r in rows0.itertuples():
    party = foes_of.get((r.starter, r.battle)) or []
    if not party:
        continue
    atk = attack_types(r.moves)
    form = BYNAME[r.became]["types"]
    off = np.mean([max([mult(a, SPECIES[m["species"]]["types"]) for a in atk] or [1.0]) for m in party])
    dmg = [MOVES[mv]["type"] for m in party for mv in m["moves"] if MOVES[mv]["power"] > 1]
    dfn = np.mean([mult(t, form) for t in dmg]) if dmg else 1.0
    st = BYNAME[r.became]["stats"]
    cell.append((r.family, r.starter, r.battle, r.saved, off, dfn, sum(st)))
cell = pd.DataFrame(cell, columns=["family", "starter", "battle", "saved", "off", "dfn", "bst"])
cellm = cell.groupby(["family", "battle"]).mean(numeric_only=True).reset_index()
within = []
for b, d in cellm.groupby("battle"):
    if len(d) >= 8:
        within.append((b, d.saved.corr(d.off, method="spearman"), d.saved.corr(-d.dfn, method="spearman"), d.saved.corr(d.bst, method="spearman")))
within = pd.DataFrame(within, columns=["battle", "off", "dfn", "bst"])

feat = pd.DataFrame(index=main.index)
for f in main.index:
    form = BYNAME[became[f]]
    st = form["stats"]
    feat.loc[f, "BST"] = sum(st)
    feat.loc[f, "Attack (higher of Atk, SpA)"] = max(st[1], st[4])
    feat.loc[f, "Speed"] = st[3]
    feat.loc[f, "Bulk (HP x mean def.)"] = st[0] * (st[2] + st[5]) / 2
    sub = cellm[cellm.family == f]
    feat.loc[f, "Offensive matchup"] = sub.off.mean()
    feat.loc[f, "Defensive matchup"] = -sub.dfn.mean()
    feat.loc[f, "Badges before catch"] = first[f]
    tm_types = {MOVES[TM_MOVES[n - 1]]["type"] for n in form.get("tms", []) if MOVES[TM_MOVES[n - 1]]["power"] > 1}
    feat.loc[f, "TM coverage (attack types)"] = len(tm_types)
feat = feat.astype(float)
X = (feat - feat.mean()) / feat.std()
y_there = there.reindex(main.index)
y_game = main
def ols(y, Xm):
    A = np.column_stack([np.ones(len(Xm)), Xm.values])
    coef, *_ = np.linalg.lstsq(A, y.values, rcond=None)
    pred = A @ coef
    r2 = 1 - ((y.values - pred) ** 2).sum() / ((y.values - y.values.mean()) ** 2).sum()
    return pd.Series(coef[1:], index=Xm.columns), r2
used = ["Offensive matchup", "Defensive matchup", "Attack (higher of Atk, SpA)", "Speed", "Bulk (HP x mean def.)", "Badges before catch", "TM coverage (attack types)"]
coef, r2 = ols(y_game, X[used])
drop = {c: r2 - ols(y_game, X[[u for u in used if u != c]])[1] for c in used}
boot_coef = []
for _ in range(2000):
    idx = RNG.integers(0, len(X), len(X))
    boot_coef.append(ols(y_game.iloc[idx], X[used].iloc[idx])[0])
boot_coef = pd.DataFrame(boot_coef)
coef_lo, coef_hi = boot_coef.quantile(0.05), boot_coef.quantile(0.95)
spear_feat = {c: y_game.corr(feat[c], method="spearman") for c in used + ["BST"]}
# The whole-game score is the score once caught times the share of battles available, so availability is
# partly built into it; the same model on the score once caught separates the two.
coef_c, r2_c = ols(y_there, X[used])
drop_c = {c: r2_c - ols(y_there, X[[u for u in used if u != c]])[1] for c in used}
boot_c = pd.DataFrame([ols(y_there.iloc[idx], X[used].iloc[idx])[0] for idx in (RNG.integers(0, len(X), len(X)) for _ in range(2000))])
coefc_lo, coefc_hi = boot_c.quantile(0.05), boot_c.quantile(0.95)

tm_gain = None
if "With TMs" in variants:
    tm_gain = (variants["With TMs"] - variants["Main (mean of seeds)"]).sort_values(ascending=False)
    tm_gain_rho = tm_gain.corr(feat["TM coverage (attack types)"], method="spearman")

# ---------- Smogon's in-game tier list (retrieved December 2026) ----------
SMOGON = {
    "S": ["Abra", "Jynx", "Mr. Mime"],
    "A": ["Clefairy", "Eevee (Vaporeon)", "Gastly (Trade)", "Mankey", "Nidoran♂", "Snorlax", "Squirtle", "Staryu"],
    "B": ["Articuno", "Bulbasaur", "Charmander", "Doduo", "Exeggcute", "Gastly (No Trade)", "Growlithe", "Lapras", "Magikarp", "Nidoran♀", "Psyduck", "Spearow", "Tentacool", "Zapdos"],
    "C": ["Bellsprout", "Caterpie", "Drowzee", "Eevee (Flareon)", "Eevee (Jolteon)", "Electabuzz", "Farfetch'd", "Geodude (Trade)", "Goldeen", "Hitmonchan", "Hitmonlee", "Horsea", "Krabby", "Machop (Trade)", "Magnemite", "Meowth", "Oddish", "Pikachu", "Pinsir", "Poliwag", "Rattata", "Scyther", "Seel", "Shellder", "Slowpoke", "Venonat", "Voltorb", "Vulpix"],
    "D": ["Aerodactyl", "Cubone", "Diglett", "Dratini", "Ekans", "Geodude (No Trade)", "Grimer", "Jigglypuff", "Kabuto", "Kangaskhan", "Koffing", "Machop (No Trade)", "Magmar", "Moltres", "Omanyte", "Paras", "Pidgey", "Ponyta", "Rhyhorn", "Sandshrew", "Tangela", "Tauros", "Weedle", "Zubat"],
    "E": ["Chansey", "Ditto", "Lickitung", "Onix", "Porygon"],
}
TIER_VALUE = {"S": 6, "A": 5, "B": 4, "C": 3, "D": 2, "E": 1}
if GAME == "emerald":  # Smogon's Ruby, Sapphire and Emerald list; entries not in Emerald are dropped
    RSE = {
        "High": "Abra, Chinchou, Electrike, Groudon (Ruby only), Kyogre (Sapphire only), Lotad (Sapphire and Emerald only), Mudkip, Ralts, Rayquaza (Emerald only), Shroomish, Skarmory, Staryu, Taillow, Tentacool, Torchic, Treecko, Tropius, Whismur, Wingull, Zangoose (Ruby only), Zigzagoon",
        "Middle": "Anorith, Barboach, Carvanha, Doduo, Feebas, Geodude, Heracross, Machop, Magikarp, Magnemite, Makuhita, Marill, Meditite (Ruby and Sapphire only), Numel, Oddish, Psyduck, Regice, Slakoth, Spheal, Spoink, Vulpix",
        "Low": "Absol, Aron, Bagon, Cacnea, Castform, Corphish, Duskull, Grimer, Gulpin, Koffing, Lileep, Lunatone (Sapphire only), Natu, Pikachu, Pinsir, Poochyena, Regirock, Registeel, Relicanth, Rhyhorn, Sableye (Sapphire and Emerald only), Seedot (Ruby and Emerald only), Shuppet, Slugma, Snorunt, Solrock (Ruby and Emerald only), Swablu, Torkoal, Trapinch, Wailmer, Wurmple, Zubat",
        "Bottom": "Chimecho, Clamperl, Goldeen, Illumise, Jigglypuff, Luvdisc, Mawile, Minun, Nincada, Nosepass, Plusle, Roselia (Ruby and Sapphire only), Sandshrew, Seviper (Sapphire and Emerald only), Skitty, Spinda, Surskit, Volbeat, Voltorb, Wobbuffet",
    }
    SMOGON = {t: [n.split(" (")[0] for n in names.split(", ") if not re.search(r"\((Ruby|Sapphire|Ruby and Sapphire) only\)", n)] for t, names in RSE.items()}
    TIER_VALUE = {"High": 4, "Middle": 3, "Low": 2, "Bottom": 1}
smo = {}
for tier, names in SMOGON.items():
    for n in names:
        key = n.replace(" (No Trade)", "")  # our runs never trade
        if "(Trade)" in n:
            continue
        smo[key] = tier
ours = {f: f for f in main.index}
ours.update({f.split(" (")[0]: f for f in main.index if " (" not in f})
common = [f for f in main.index if f in smo or f.split(" (")[0] in smo and " (" not in f]
common = [f for f in main.index if f in smo]
smo_val = pd.Series({f: TIER_VALUE[smo[f]] for f in common})
rho_smogon = main[common].corr(smo_val, method="spearman")
rho_smogon_tms = variants["With TMs"][common].corr(smo_val, method="spearman") if "With TMs" in variants else np.nan
rho_smogon_there = there[common].corr(smo_val, method="spearman")
pct_ours = main[common].rank(pct=True)
pct_smo = smo_val.rank(pct=True)
gap = (pct_ours - pct_smo).sort_values()

# ---------- monotonicity of the search ----------
mono = RESULTS / "monotone.csv"
mono_stats = None
if mono.exists():
    m = pd.read_csv(mono)
    m = m[m.bisect_need.notna()]
    mono_stats = (len(m), (m.scan_need < m.bisect_need).mean(), (m.bisect_need - m.scan_need)[m.scan_need < m.bisect_need].median() if (m.scan_need < m.bisect_need).any() else 0,
                  m.crossings.gt(1).mean())

# ---------- damage validation (research/validation/damage.js) ----------
VAL = HERE.parent / "validation"
val = json.load(open(VAL / "damage_results.json"))  # the same engine for both games; reported once
mis = pd.read_csv(VAL / "damage_mismatches.csv")
is_damp = (mis.def_ability == "Damp") & mis.move.isin(["Explosion", "Selfdestruct"])
dual = {"Charizard", "Moltres", "Ho-Oh", "Camerupt", "Numel", "Sableye"}

# ---------- numbers for the text ----------
mac = {
    "nfamilies": len(FAMILIES), "nseeds": len(SEEDS), "npairings": f"{len(allmain[allmain.family != CONTROL]) // len(SEEDS):,}".replace(",", "{,}"),
    "nboot": f"{B:,}".replace(",", "{,}"),
    "first": became[main.index[0]], "second": became[main.index[1]], "third": became[main.index[2]],
    "firstscore": f"{main.iloc[0]:.1f}", "firstnet": f"{net[main.index[0]]:.1f}",
    "ptopthreeA": f"{100 * p_top3.iloc[0]:.0f}", "ptopthreeB": f"{100 * p_top3.iloc[1]:.0f}", "ptopthreeC": f"{100 * p_top3.iloc[2]:.0f}",
    "nleading": (group == "leading").sum(), "ntrailing": (group == "trailing").sum(), "nmiddle": (group == "middle").sum(),
    "controlmean": f"{control_mean:.1f}", "medianscore": f"{main.median():.1f}", "mediannet": f"{net.median():.1f}",
    "sharelate": f"{100 * share_late:.0f}", "sharecens": f"{100 * share_cens:.0f}",
    "seedsd": f"{seed_sd.mean():.2f}", "seedsame": f"{100 * (seed_sd == 0).mean():.0f}", "rhoseedmin": f"{rho_min_seed:.2f}",
    "rhoBC": f"{starter_rho.iloc[0, 1]:.2f}", "rhoBS": f"{starter_rho.iloc[0, 2]:.2f}", "rhoCS": f"{starter_rho.iloc[1, 2]:.2f}",
    "rsquared": f"{r2:.2f}", "withinoff": f"{within.off.median():.2f}", "withindfn": f"{within.dfn.median():.2f}", "withinbst": f"{within.bst.median():.2f}",
    "withinoffpos": f"{(within.off > 0).sum()}", "withinbattles": len(within),
    "rhosmogon": f"{rho_smogon:.2f}", "rhosmogontms": f"{rho_smogon_tms:.2f}", "rhosmogonthere": f"{rho_smogon_there:.2f}", "nsmogon": len(common),
    "robusttopthree": "yes" if robust_top3 else "no",
    "valhits": f"{val['hits']:,}".replace(",", "{,}"), "valsame": f"{val['identical']:,}".replace(",", "{,}"),
    "valshare": f"{100 * val['share_identical']:.2f}", "valcalc": val["calc_version"], "valdamp": int(is_damp.sum()),
    "valorder": int((~is_damp & (mis.max_diff <= 1)).sum()), "valother": int((~is_damp & (mis.max_diff > 1)).sum()),
}
sens = {label: rho for label, rho, *_ in sens_rows}
SENSKEY = {"Net of control partner": "net", "Relative (saved / solo level)": "rel", "Censored rows dropped": "cens", "Saving capped at 10 levels": "cap",
           "Before the Elite Four": "early", "Gym leaders only": "gyms", "Threshold 50\\%": "low", "Threshold 90\\%": "high", "With TMs": "tms"}
for label, key in SENSKEY.items():
    if label in sens: mac[f"rho{key}"] = f"{sens[label]:.2f}"
mac.update({"rsquaredthere": f"{r2_c:.2f}", "dropbadges": f"{drop['Badges before catch']:.2f}", "dropbadgesthere": f"{drop_c['Badges before catch']:.2f}",
            "coefbadges": f"{-coef['Badges before catch']:.1f}", "coefbadgesthere": f"{coef_c['Badges before catch']:.1f}",
            "dropattack": f"{drop['Attack (higher of Atk, SpA)']:.2f}", "dropattackthere": f"{drop_c['Attack (higher of Atk, SpA)']:.2f}",
            "nbeatcontrol": int((main > control_mean + 1e-9).sum()), "netkeep": next((t10 for label, _, _, t10, _ in sens_rows if label.startswith("Net")), "n/a"), "nsensrows": len(sens_rows) - 1,
            "ntopthreefirst": sum(main.index[0] in v.sort_values(ascending=False).index[:3] for v in variants.values()),
            "ntopthreesecond": sum(main.index[1] in v.sort_values(ascending=False).index[:3] for v in variants.values()), "nvariants": len(variants)})
if "With TMs" in variants:
    tms_file = RESULTS / "tiers_tms.csv"
    tm_ctrl = pd.read_csv(tms_file).query("family == @CONTROL").saved.sum() / (len(STARTERS) * NB)
    mac["controltms"] = f"{tm_ctrl:.1f}"
    mac["nbeatcontroltms"] = int((variants["With TMs"] > tm_ctrl + 1e-9).sum())
    a0, a1 = pd.read_csv(RESULTS / "starters_solo.csv"), pd.read_csv(RESULTS / "starters_solo_tms.csv")
    both = a0.merge(a1, on=["starter", "battle"], suffixes=("", "_tms")).dropna(subset=["need_level", "need_level_tms"])
    mac["tmsolo"] = f"{(both.need_level - both.need_level_tms).mean():.1f}"
for k in ("tmgainrho", "tmgainers", "monon", "monolower", "monogap", "monomulti"):
    mac.setdefault(k, "n/a")  # filled below when that run exists
if tm_gain is not None:
    mac["tmgainrho"] = f"{tm_gain_rho:.2f}"
    mac["tmgainers"] = ", ".join(became[f] for f in tm_gain.index[:4])
if mono_stats:
    mac.update({"monon": mono_stats[0], "monolower": f"{100 * mono_stats[1]:.1f}", "monogap": f"{mono_stats[2]:.0f}", "monomulti": f"{100 * mono_stats[3]:.0f}"})
(OUT / "numbers.tex").write_text("".join(macro(k, v) for k, v in mac.items()))

# ---------- figures ----------
# 1. ranking with uncertainty
top = main.index[:30][::-1]
fig, ax = plt.subplots(figsize=(3.35, 4.8))
ys = np.arange(len(top))
ax.hlines(ys, [lo[f] for f in top], [hi[f] for f in top], color="#999", lw=1)
ax.scatter([rank[f] for f in top], ys, c=[GROUP_COLORS[group[f]] for f in top], s=14, zorder=3)
ax.set_yticks(ys, [f"{became[f]} ({first[f]})" for f in top])
ax.set_xlabel("rank, with 90% interval (battles, starters, seeds resampled)")
ax.invert_xaxis()
for g_, c in GROUP_COLORS.items():
    ax.scatter([], [], c=c, s=14, label=g_)
ax.legend(frameon=False, loc="lower left")
fig.tight_layout(); fig.savefig(OUT / "fig_ranking.pdf"); plt.close(fig)

# 2. per battle
order = [f"{b}. {tex(gym_titles[b])}" for b in BATTLES]
hm = per_battle.where(avail_any).reindex(main.index[:30])
cmap = plt.get_cmap("YlOrRd").copy(); cmap.set_bad("white")
fig, ax = plt.subplots(figsize=(7, 4.4))
im = ax.imshow(np.ma.masked_invalid(hm.values), aspect="auto", cmap=cmap, vmin=0, interpolation="nearest")
ax.set_yticks(range(len(hm)), [became[f] for f in hm.index])
ax.set_xticks(range(len(BATTLES)), order, rotation=55, ha="right")
fig.colorbar(im, ax=ax, label="levels saved (mean of starters and seeds)", shrink=0.8, pad=0.01)
fig.tight_layout(); fig.savefig(OUT / "fig_heatmap.pdf"); plt.close(fig)

# 3. availability
fig, ax = plt.subplots(figsize=(3.35, 2.7))
sc = ax.scatter(there, main, c=first.reindex(main.index), cmap="viridis", s=12, edgecolor="none")
for f in main.index:
    if rank[f] <= 4 or main[f] <= main.quantile(0.04):
        right = there[f] > there.quantile(0.9)
        ax.annotate(became[f], (there[f], main[f]), fontsize=5.5, xytext=(-2 if right else 2, 1.5), textcoords="offset points", ha="right" if right else "left")
fig.colorbar(sc, ax=ax, label="badges before it can be caught", pad=0.01)
ax.set_xlabel("levels saved per battle once caught"); ax.set_ylabel("levels saved per battle, whole game")
fig.tight_layout(); fig.savefig(OUT / "fig_availability.pdf"); plt.close(fig)

# 4. the opposition
fig, axs = plt.subplots(1, 2, figsize=(7, 2.2))
for ax, cnt, ttl in [(axs[0], opp_types, "types of the opposing Pokémon"), (axs[1], opp_move_types, "types of their attacking moves")]:
    items = sorted(cnt.items(), key=lambda kv: -kv[1])
    ax.bar([k for k, _ in items], [v for _, v in items], color="#5d6d7e")
    ax.set_title(ttl); ax.tick_params(axis="x", rotation=60)
fig.tight_layout(); fig.savefig(OUT / "fig_opposition.pdf"); plt.close(fig)

# 5. what explains the score
fig, ax = plt.subplots(figsize=(3.35, 2.4))
ys = np.arange(len(used))[::-1]
ax.errorbar(coef_c[used], ys + 0.15, xerr=[coef_c[used] - coefc_lo[used], coefc_hi[used] - coef_c[used]], fmt="o", color="#b03a2e", ms=3, ecolor="#b03a2e", elinewidth=1, label="once caught")
ax.errorbar(coef[used], ys - 0.15, xerr=[coef[used] - coef_lo[used], coef_hi[used] - coef[used]], fmt="s", color="#777", ms=3, ecolor="#aaa", elinewidth=1, label="whole game")
ax.axvline(0, color="#999", lw=0.8)
ax.set_yticks(ys, used)
ax.legend(fontsize=6, frameon=False, loc="lower right")
ax.set_xlabel("effect of +1 SD (levels saved per battle)")
fig.tight_layout(); fig.savefig(OUT / "fig_explain.pdf"); plt.close(fig)

# 6. against Smogon
fig, ax = plt.subplots(figsize=(3.35, 2.3))
for tier, v in TIER_VALUE.items():
    fs = [f for f in common if smo[f] == tier]
    ax.scatter([v + RNG.uniform(-0.15, 0.15) for _ in fs], [main[f] for f in fs], s=10, color="#5d6d7e")
ax.set_xticks(list(TIER_VALUE.values()), list(TIER_VALUE.keys()))
ax.set_xlabel("Smogon in-game tier"); ax.set_ylabel("whole-game score (this study)")
fig.tight_layout(); fig.savefig(OUT / "fig_smogon.pdf"); plt.close(fig)

# ---------- tables ----------
def write(name, rows):
    (OUT / name).write_text("\n".join(rows) + "\n")

write("tab_top.tex", [f"{rank[f]} & {tex(became[f])} & {tex(types_of(became[f]))} & {first[f]} & {main[f]:.1f} & {net[f]:+.1f} & {there[f]:.1f} & {int(lo[f])}--{int(hi[f])} & {100 * p_top3[f]:.0f} \\\\"
                      for f in main.index[:15]])
form_at = allmain[allmain.became.astype(bool)].groupby(["family", "battle"]).became.agg(lambda x: x.mode().iloc[0])
fa = lambda f, b: form_at.get((f, b), caught[f])  # the form it has in that battle
write("tab_types.tex", [f"{b} & {tex(t)} & {lvl} & {n} & " + "; ".join(f"{tex(fa(f, b))} ({tex(types_of(fa(f, b)))}, {v:.1f})" for f, v in top.items())
                        + f" & {m:.1f}{'' if ties <= 3 else f' ({ties} within 1)'} \\\\" for b, t, lvl, n, top, m, ties in battle_rows])
write("tab_sens.tex", [f"{label} & {rho:.2f} & {t3} & {t10}/10 \\\\" for label, rho, t3, t10, _ in sens_rows])
write("tab_explain.tex", [f"{c} & {coef_c[c]:+.2f} & [{coefc_lo[c]:+.2f}, {coefc_hi[c]:+.2f}] & {drop_c[c]:.2f} & {coef[c]:+.2f} & {drop[c]:.2f} \\\\" for c in used])
write("tab_smogon.tex", [f"{tex(became[f])} & {smo[f]} & {rank[f]} \\\\" for f in list(gap.index[:6]) + list(gap.index[-6:])])
write("tab_battles.tex", [f"{x['battle']} & {tex(x['title'])} & {x['badges']} & {x['level']} \\\\" for x in MAIN[STARTERS[0]]])
acq = {"Gift": "gift", "Game Corner prize": "coins", "One only": "one-time"}
write("tab_full.tex", [f"{rank[f]} & {group[f][0].upper()} & {tex(became[f])} & {tex(caught[f])} & {tex(place[f])} & {acq.get(how[f], '')} & {first[f]} & {main[f]:.1f} & {net[f]:+.1f} & {there[f]:.1f} & "
                       f"{int(lo[f])}--{int(hi[f])} & {per_starter.loc[f, STARTERS[0]]:.1f} & {per_starter.loc[f, STARTERS[1]]:.1f} & {per_starter.loc[f, STARTERS[2]]:.1f} & "
                       f"{smo.get(f, '--')} \\\\" for f in main.index])
# ---------- study 5: the experience budget (research/studies/budget.js) ----------
bfile = RESULTS / "budget.csv"
if bfile.exists():
    bd = pd.read_csv(bfile)
    bd["offset"] = bd.offset.astype(str)
    bd = bd[bd.battle.isin(BATTLES)]
    # share of the starter's experience saved, per battle (0 before a family is available), per starter
    cellb = bd.pivot_table(index=["family", "starter"], columns="battle", values="share_saved").reindex(columns=BATTLES).fillna(0)
    per_sb = cellb.mean(axis=1).unstack("starter")
    bscore = per_sb.mean(axis=1)
    bctrl = bscore.get(CONTROL, np.nan)
    bscore = bscore.drop(CONTROL, errors="ignore").sort_values(ascending=False)
    brank = pd.Series(np.arange(1, len(bscore) + 1), index=bscore.index)
    # bands: battles and starters resampled, as for the main score
    arr = np.stack([cellb.xs(st, level="starter").reindex(bscore.index).values for st in STARTERS])  # starter x family x battle
    reps = []
    for _ in range(2000):
        sb = RNG.integers(0, len(STARTERS), len(STARTERS)); bb = RNG.integers(0, arr.shape[2], arr.shape[2])
        v = arr[sb][:, :, bb].mean(axis=(0, 2))
        reps.append(pd.Series(v, index=bscore.index).rank(ascending=False, method="min"))
    reps = pd.DataFrame(reps)
    blo, bhi = reps.quantile(0.05), reps.quantile(0.95)
    btop3 = (reps <= 3).mean()
    common_b = [f for f in bscore.index if f in main.index]
    rows_b = bd[bd.family != CONTROL]
    shares = rows_b.offset.value_counts(normalize=True)
    bm = {"bnfam": len(bscore), "bfirst": became[bscore.index[0]], "bsecond": became[bscore.index[1]], "bthird": became[bscore.index[2]],
          "bfirstshare": f"{100 * bscore.iloc[0]:.0f}", "bcontrol": f"{100 * bctrl:.0f}",
          "bbeatcontrol": int((bscore > bctrl + 1e-12).sum()), "bmedian": f"{100 * bscore.median():.0f}",
          "brho": f"{bscore[common_b].corr(main[common_b], method='spearman'):.2f}",
          "balone": f"{100 * shares.get('alone', 0):.0f}", "bcaught": f"{100 * shares.get('caught', 0):.0f}",
          "bahead": f"{100 * rows_b.offset.isin(['5', '10']).mean():.0f}", "bbehind": f"{100 * rows_b.offset.isin(['-5', '-10']).mean():.0f}",
          "bsame": f"{100 * (rows_b.offset == '0').mean():.0f}",
          "bpositive": int((bscore > 0.005).sum()),
          "bstarterrho": f"{per_sb.drop(CONTROL, errors='ignore').corr(method='spearman').values[np.triu_indices(3, 1)].min():.2f}"}
    for name in ("Magikarp", "Abra", "Drowzee", "Eevee (Vaporeon)", "Lapras", "Nidoran♂"):
        if name in brank:
            key = "brank" + "".join(ch for ch in became.get(name, name) if ch.isalpha()).lower()
            bm[key] = int(brank[name])
    (OUT / "budget.tex").write_text("".join(macro(k, v) for k, v in bm.items()))
    write("tab_budget.tex", [f"{brank[f]} & {tex(became[f])} & {first[f]} & {100 * bscore[f]:.0f} & {int(blo[f])}--{int(bhi[f])} & {100 * btop3[f]:.0f} & {rank.get(f, '--')} \\\\"
                              for f in bscore.index[:15]])
    print("budget: top", list(bscore.index[:5]), "control", round(bctrl, 3), bm)
print("missing parties:", missing_parties)
print(f"wrote {OUT.relative_to(HERE.parent.parent)}: top3 {list(main.index[:3])}, groups {group.value_counts().to_dict()}, R2 {r2:.2f}, rho smogon {rho_smogon:.2f}")
