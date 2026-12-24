"""Figures, tables and numbers for the tier-list paper, all from research/results/tiers.csv.

Run:  python research/paper/make_figures.py   (then latexmk -pdf tiers.tex in research/paper)
"""
from __future__ import annotations

import glob
import json
from pathlib import Path

import matplotlib
import numpy as np
import pandas as pd

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = Path(__file__).resolve().parent
RESULTS = HERE.parent / "results"
OUT = HERE / "generated"
OUT.mkdir(exist_ok=True)
BATTLES = 21  # main battles after the first, which is in the lab with only your starter

plt.rcParams.update({
    "font.family": "serif", "font.size": 8, "axes.titlesize": 8, "axes.labelsize": 8,
    "xtick.labelsize": 7, "ytick.labelsize": 7, "legend.fontsize": 7,
    "axes.spines.top": False, "axes.spines.right": False, "pdf.fonttype": 42,
})
TIER_COLORS = {"S": "#b03a2e", "A": "#d68910", "B": "#b7950b", "C": "#7f8c8d", "D": "#bdc3c7"}

t = pd.read_csv(RESULTS / "tiers.csv")
solo = pd.read_csv(RESULTS / "starters_solo.csv")
battle = json.load(open(glob.glob(str(HERE.parent / "data" / "*" / "battle.json"))[0]))
type_names = battle["types"]
by_name = {v["name"]: v for v in battle["species"].values()}


def types_of(name: str) -> str:
    ts = list(dict.fromkeys(by_name[name]["types"]))
    return "/".join(type_names[x] for x in ts)


def tex(s) -> str:
    s = str(s).replace("Rival Terry", "Rival").replace("Champion Terry", "Champion")
    return s.replace("&", r"\&").replace("%", r"\%").replace("♂", r"\male{}").replace("♀", r"\female{}").replace("é", r"\'e")


# ---------- the score ----------
per = t.groupby(["family", "starter"]).agg(total=("saved", "sum"), there=("saved", "mean")).reset_index()
per["game"] = per.total / BATTLES
became = t.sort_values("battle").groupby("family").became.last()
info = t.groupby("family").agg(caught=("caught", "first"), place=("place", "first"), how=("how", "first"), badges=("from_badges", "first"))
score = per.groupby("family").agg(game=("game", "mean"), there=("there", "mean"), lo=("game", "min"), hi=("game", "max")).join(info)
score["as"] = became
score = score.sort_values("game", ascending=False)
q = score.game.quantile
score["tier"] = np.select([score.game >= q(0.9), score.game >= q(0.7), score.game >= q(0.5), score.game >= q(0.3)], ["S", "A", "B", "C"], "D")
score["rank"] = np.arange(1, len(score) + 1)
by_starter = per.pivot(index="family", columns="starter", values="game")

# ---------- robustness: bootstrap over battles, agreement between starters ----------
rng = np.random.default_rng(1)
battles = sorted(t.battle.unique())
grid = t.groupby(["family", "battle"]).saved.mean().unstack().reindex(columns=battles).fillna(0)
draws = []
for _ in range(2000):
    pick = rng.choice(battles, len(battles))
    draws.append(grid[pick].sum(axis=1).rank(ascending=False, method="min"))
R = pd.concat(draws, axis=1).reindex(score.index)
score["rank_lo"] = R.quantile(0.05, axis=1)
score["rank_hi"] = R.quantile(0.95, axis=1)
score["p_top3"] = (R <= 3).mean(axis=1)
rho = by_starter.corr(method="spearman")

# ---------- numbers used in the text ----------
main = solo[solo.starter == "Charmander"].sort_values("battle")
macros = {
    "nfamilies": t.family.nunique(), "npairings": f"{len(t):,}".replace(",", "{,}"),
    "nbattles": len(main), "floorpct": f"{100 * t.floor.mean():.1f}",
    "topname": score.index[0], "topas": score["as"].iloc[0], "topgame": f"{score.game.iloc[0]:.1f}",
    "toptopthree": f"{100 * score.p_top3.iloc[0]:.1f}",
    "rhoBC": f"{rho.loc['Bulbasaur', 'Charmander']:.2f}", "rhoBS": f"{rho.loc['Bulbasaur', 'Squirtle']:.2f}",
    "rhoCS": f"{rho.loc['Charmander', 'Squirtle']:.2f}",
    "helpB": f"{by_starter.Bulbasaur.mean():.1f}", "helpC": f"{by_starter.Charmander.mean():.1f}", "helpS": f"{by_starter.Squirtle.mean():.1f}",
}
with open(OUT / "numbers.tex", "w") as f:
    for k, v in macros.items():
        f.write(f"\\newcommand{{\\{k}}}{{{tex(v)}}}\n")

# ---------- figure 1: the 30 most useful ----------
top = score.head(30)[::-1]
fig, ax = plt.subplots(figsize=(3.35, 4.6))
ax.barh(range(len(top)), top.game, color=[TIER_COLORS[x] for x in top.tier], height=0.75)
ax.errorbar(top.game, range(len(top)), xerr=[top.game - top.lo, top.hi - top.game], fmt="none", ecolor="#333", elinewidth=0.6, capsize=1.5)
ax.set_yticks(range(len(top)), [f"{r['as']} ({r.badges})" for _, r in top.iterrows()])
ax.set_xlabel("levels saved per main battle, whole game")
handles = [plt.Rectangle((0, 0), 1, 1, color=c) for c in TIER_COLORS.values()]
ax.legend(handles, [f"tier {k}" for k in TIER_COLORS], loc="lower center", bbox_to_anchor=(0.4, 1.0), frameon=False, ncol=5, handlelength=0.8, columnspacing=0.8)
ax.margins(y=0.01)
fig.tight_layout()
fig.savefig(OUT / "fig_top30.pdf")
plt.close(fig)

# ---------- figure 2: per battle ----------
order = main.apply(lambda r: f"{r.battle}. {tex(r.title)}", axis=1).tolist()
hm = t.groupby(["family", "battle"]).saved.mean().unstack().reindex(score.head(30).index)
fig, ax = plt.subplots(figsize=(7, 4.4))
cmap = plt.get_cmap("YlOrRd").copy()
cmap.set_bad("white")
im = ax.imshow(np.ma.masked_invalid(hm.values), aspect="auto", cmap=cmap, vmin=0, interpolation="nearest")
ax.set_yticks(range(len(hm)), [score.loc[f, "as"] for f in hm.index])
ax.set_xticks(range(len(hm.columns)), [order[c - 1] for c in hm.columns], rotation=55, ha="right")
fig.colorbar(im, ax=ax, label="levels saved (mean of three starters)", shrink=0.8, pad=0.01)
fig.tight_layout()
fig.savefig(OUT / "fig_heatmap.pdf")
plt.close(fig)

# ---------- figure 3: early versus strong ----------
fig, ax = plt.subplots(figsize=(3.35, 2.7))
sc = ax.scatter(score.there, score.game, c=score.badges, cmap="viridis", s=12, edgecolor="none")
for name, r in score.iterrows():
    if r["rank"] <= 4 or r.game <= 1.5:
        right = r.there > 13  # near the right edge: put the name on the left
        ax.annotate(r["as"], (r.there, r.game), fontsize=5.5, xytext=(-2 if right else 2, 1.5), textcoords="offset points", ha="right" if right else "left")
fig.colorbar(sc, ax=ax, label="badges before it can be caught", pad=0.01)
ax.set_xlabel("levels saved per battle once caught")
ax.set_ylabel("levels saved per battle, whole game")
fig.tight_layout()
fig.savefig(OUT / "fig_availability.pdf")
plt.close(fig)

# ---------- figure 4: bootstrap rank intervals ----------
b = score.head(20)[::-1]
fig, ax = plt.subplots(figsize=(3.35, 3.2))
ax.hlines(range(len(b)), b.rank_lo, b.rank_hi, color="#555", lw=1.2)
ax.plot(b["rank"], range(len(b)), "o", color="#b03a2e", ms=3)
ax.set_yticks(range(len(b)), b["as"])
ax.set_xlabel("rank, with 90% bootstrap interval")
ax.invert_xaxis()
fig.tight_layout()
fig.savefig(OUT / "fig_bootstrap.pdf")
plt.close(fig)

# ---------- table: top 15 ----------
rows = []
for name, r in score.head(15).iterrows():
    rows.append(f"{r['rank']} & {r.tier} & {tex(r['as'])} & {tex(types_of(r['as']))} & {r.badges} & {r.game:.1f} & {r.there:.1f} & {int(r.rank_lo)}--{int(r.rank_hi)} \\\\")
(OUT / "tab_top.tex").write_text("\n".join(rows) + "\n")

# ---------- table: best helpers per battle, with their types ----------
bt = t.groupby(["battle", "title", "became"]).saved.mean().reset_index()
rows = []
for n, d in bt.groupby("battle"):
    best = d.sort_values("saved", ascending=False).head(3)
    lvl = main.set_index("battle").loc[n, "boss_level"]
    cells = "; ".join(f"{tex(x.became)} ({tex(types_of(x.became))}, {x.saved:.0f})" for x in best.itertuples())
    rows.append(f"{n} & {tex(d.title.iloc[0])} & {lvl} & {cells} \\\\")
(OUT / "tab_types.tex").write_text("\n".join(rows) + "\n")

# ---------- table: everyone (appendix) ----------
rows = []
for name, r in score.iterrows():
    rows.append(f"{r['rank']} & {r.tier} & {tex(r['as'])} & {tex(r.caught)} & {tex(r.place)} & {r.badges} & {r.game:.1f} & {r.there:.1f} & "
                f"{by_starter.loc[name, 'Bulbasaur']:.1f} & {by_starter.loc[name, 'Charmander']:.1f} & {by_starter.loc[name, 'Squirtle']:.1f} \\\\")
(OUT / "tab_full.tex").write_text("\n".join(rows) + "\n")

# ---------- table: the main battles ----------
rows = [f"{r.battle} & {tex(r.title)} & {r.badges} & {r.boss_level} \\\\" for r in main.itertuples()]
(OUT / "tab_battles.tex").write_text("\n".join(rows) + "\n")
print(f"wrote {len(list(OUT.iterdir()))} files to {OUT.relative_to(HERE.parent.parent)}")
