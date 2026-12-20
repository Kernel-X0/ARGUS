#!/usr/bin/env python3
"""Fine-tunes paraphrase-multilingual-MiniLM-L12-v2 on pairs exported by `argus export-pairs`.

    pip install sentence-transformers
    argus export-pairs --db data/argus.db --out paires.tsv
    python3 tools/finetune/finetune.py paires.tsv --out modele-affine
    argus model eval tools/regroupement-eval.tsv --db data/argus.db      # modèle actuel (référence)
    argus model install --from modele-affine --db data/argus.db           # remplace (l'ancien est gardé)
    argus model eval tools/regroupement-eval.tsv --db data/argus.db      # modèle affiné

Why a contrastive loss on pairs: ARGUS only needs "same story or not". OnlineContrastiveLoss pulls same-story
pairs together and pushes the hardest different-story pairs apart, which is what the join thresholds rely on.
A small learning rate and few epochs keep the model from forgetting its 50+ languages.
"""
import argparse, random, sys
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("pairs")
ap.add_argument("--out", default="modele-affine")
ap.add_argument("--base", default="sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2")
ap.add_argument("--epochs", type=int, default=2)
ap.add_argument("--lr", type=float, default=1e-5)
ap.add_argument("--batch", type=int, default=16)
ap.add_argument("--holdout", type=float, default=0.2, help="share of pairs kept for the final check")
a = ap.parse_args()

from sentence_transformers import SentenceTransformer, InputExample, losses, evaluation
from torch.utils.data import DataLoader

rows = [l.rstrip("\n").split("\t") for l in Path(a.pairs).read_text(encoding="utf-8").splitlines() if l.count("\t") >= 2]
pairs = [(int(r[0]), r[1], r[2]) for r in rows]
pos = sum(p[0] for p in pairs)
if pos < 100 or len(pairs) - pos < 100:
    sys.exit(f"Trop peu de paires ({pos} positives, {len(pairs) - pos} négatives) : qualifiez d'abord davantage de récits.")
random.seed(7)
random.shuffle(pairs)
cut = int(len(pairs) * (1 - a.holdout))
train, test = pairs[:cut], pairs[cut:]

model = SentenceTransformer(a.base)
model.max_seq_length = 128  # same as ARGUS
loader = DataLoader([InputExample(texts=[x, y], label=l) for l, x, y in train], shuffle=True, batch_size=a.batch)
loss = losses.OnlineContrastiveLoss(model)
ev = evaluation.BinaryClassificationEvaluator([x for _, x, _ in test], [y for _, _, y in test], [l for l, _, _ in test], name="holdout")
print("avant :", ev(model))
model.fit(train_objectives=[(loader, loss)], evaluator=ev, epochs=a.epochs, warmup_steps=int(0.1 * len(loader) * a.epochs),
          optimizer_params={"lr": a.lr}, output_path=a.out, save_best_model=True)
print("après :", ev(SentenceTransformer(a.out)))

# ARGUS expects the BERT folder itself: config.json, model.safetensors, tokenizer.json
src = Path(a.out) / "0_Transformer" if (Path(a.out) / "0_Transformer").exists() else Path(a.out)
if not (src / "model.safetensors").exists():
    SentenceTransformer(a.out)[0].auto_model.save_pretrained(src, safe_serialization=True)
print("Dossier à installer :", src)
