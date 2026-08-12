# Building a strong Rust chess engine in under 4 hours

**The fastest route to a strong CPU-only chess engine in Rust is an alpha-beta searcher built atop the `chess` crate, starting with PeSTO piece-square tables and graduating to borrowed NNUE weights if time permits.** This approach can realistically reach **2,000–2,500 CCRL Elo**—strong enough to crush club-level humans—with a stretch target of **2,750+** if NNUE integration succeeds. Training your own NNUE on CPU is infeasible in this timeframe, and AlphaZero-style approaches are out of the question without GPU clusters. The winning strategy is ruthless prioritization: use existing libraries for move generation, copy well-known evaluation values, and spend most of your time on search optimizations that deliver the largest Elo gains per hour invested.

---

## Why move generation should take zero development time

The single biggest time-saver is using an existing Rust crate for board representation and legal move generation. Writing a correct bitboard move generator from scratch—including castling, en passant, pins, and check detection—easily consumes 2+ hours for an experienced developer and is a debugging nightmare for a newcomer. Two crates stand out:

The **`chess` crate** (v3.2, MIT license) offers the fastest path. It provides magic bitboard move generation, built-in **Zobrist hashing** (essential for transposition tables), a `Game` struct for repetition detection, and copy-on-make board semantics. Its iterator-based API feels natural: `MoveGen::new_legal(&board)` gives you all legal moves immediately. At roughly **318M+ NPS** on perft benchmarks, it's faster than you'll ever need.

The **`cozy-chess` crate** (v0.3.4, MIT license) is the alternative, battle-tested in three competitive engines: Frozenight (~3,064 Elo), Black Marlin (~3,400 Elo), and Tantabus (~2,550 Elo). It uses a callback-based move generation API that may feel unfamiliar but is production-proven. It also supports Chess960 and is `no_std` compatible.

**Recommendation:** Use `chess` for its simpler API and built-in Zobrist hashing. Add it with `cargo add chess` and you instantly have legal move generation, FEN parsing, and position hashing—the entire foundation layer in one dependency.

---

## The search features that matter most, ranked by Elo per hour

Not all search improvements are equal. Data from the Rustic engine's SPRT testing, TalkChess community benchmarks, and CCRL rating progressions converge on a clear priority order. The table below ranks features by estimated Elo gain divided by implementation time for someone using a move generation library:

| Priority | Feature | Elo gain | Dev time | Why it matters |
|----------|---------|----------|----------|----------------|
| 1 | Alpha-beta + iterative deepening | Foundational | 30–40 min | Without alpha-beta, you have minimax searching b^n nodes. With it, roughly b^(n/2). Iterative deepening enables time management and feeds the transposition table. |
| 2 | Quiescence search | +100–200 | 15–20 min | Eliminates the horizon effect—without it, the engine hangs pieces on capture sequences at the search boundary. |
| 3 | MVV-LVA move ordering | +200–400 | 15–20 min | Transforms search from unusable to functional. Rustic showed depth 3 in 2 minutes without ordering vs. depth 9 in 17 seconds with it. |
| 4 | PeSTO piece-square tables | +100–200 | 15–20 min | Copy-paste the well-known tapered PST values (see below). Massive evaluation quality boost for near-zero intellectual effort. |
| 5 | Transposition table | +140 | 25–35 min | Rustic data: **+42 Elo** from TT cutoffs alone, **+100 Elo** from using the TT best-move for ordering. Requires Zobrist hashing (free with the `chess` crate). |
| 6 | Null move pruning | +100–200 | 10–15 min | Skip your turn, search at reduced depth (R=2 or 3). If the position is still winning, prune. Simple to implement, enormous gains. Disable in endgames to avoid zugzwang. |
| 7 | Killer moves | +35–56 | 15 min | Store 2 quiet moves per ply that caused beta cutoffs in sibling nodes. Cheap and effective. |
| 8 | Late move reductions (LMR) | +80–100 | 15–20 min | The formula `reduction = 1 + ln(depth) × ln(moveNumber)` lets you search late moves at reduced depth, effectively increasing search depth by 3–5 plies. |

Each additional ply of search depth adds roughly **50–70 Elo**. The combined effect of features 1–8 typically pushes an engine from ~1,000 to ~2,200–2,500 Elo when paired with good evaluation.

---

## PeSTO evaluation: 20 minutes to a surprisingly strong eval

For a time-constrained build, the PeSTO (Piece-Square Tables Only) evaluation is unbeatable in terms of strength per line of code. The PeSTO engine, which uses *nothing but* tapered material values and piece-square tables, achieved **~3,125 CCRL Blitz Elo** with a fully optimized search—proof that PSTs alone can carry an engine far.

The implementation requires exactly 14 arrays: 6 pieces × 2 phases (middlegame and endgame), plus material values for each phase. The key values to copy:

```rust
const MG_VALUE: [i32; 6] = [82, 337, 365, 477, 1025, 0];  // P, N, B, R, Q, K
const EG_VALUE: [i32; 6] = [94, 281, 297, 512, 936, 0];
```

The tapered evaluation interpolates between middlegame and endgame scores based on remaining material: `score = (mg × phase + eg × (24 - phase)) / 24`, where phase is calculated as the sum of non-pawn piece counts weighted by type (knight/bishop = 1, rook = 2, queen = 4), capped at 24. The full PST arrays are published on the Chess Programming Wiki's PeSTO page and in the Rustic chess engine tutorial at rustic-chess.org.

**A basic engine with PeSTO eval + the Tier 1–5 search features listed above will reach approximately 1,800–2,200 CCRL Elo.** That beats most humans who aren't titled players.

---

## The NNUE question: borrow weights, don't train them

Training an NNUE network on CPU in 1–2 hours is **not feasible**. Every major NNUE trainer—Stockfish's nnue-pytorch, the Bullet trainer (Rust/CUDA), Marlinflow, and Grapheus—requires a CUDA GPU. One developer reported 3 days for a single training epoch of 360M positions on CPU with PyTorch. The only CPU-capable trainer found (A1exL1ang/NNUE-Trainer) would still take tens of hours to produce a competitive network.

However, **borrowing pre-trained weights from an open-source engine is both legal and practical**. The approach:

1. **Implement a simple `(768 → 128)x2 → 1` inference engine** in Rust (~150–300 lines). The 768 inputs encode 6 piece types × 2 colors × 64 squares as binary features. Two accumulator halves represent the position from each side's perspective. The forward pass is a CReLU activation followed by a dot product with output weights.

2. **Source compatible weights** from an MIT/Apache-licensed engine. Frozenight (MIT/Apache dual-licensed, ~3,064 Elo) trains its own networks and has evolved from `768→16x2→1` to `768→384x2→1`. Smaller open-source engines like chess_inator and Eidolon also publish their trained nets. Match your architecture to the donor engine's architecture exactly.

3. **Embed the network at compile time** using Rust's `include_bytes!` macro, decompress with `ruzstd` if needed, and cast to weight arrays with the `bytemuck` crate for zero-copy loading.

The NNUE eval replaces PeSTO as your evaluation function. For a basic engine, replacing handcrafted eval with NNUE typically adds **500–700 Elo**—the BBC engine jumped from ~2,096 to ~2,750 CCRL when NNUE was added. Even Stockfish gained +80–130 Elo from NNUE, and Stockfish's classical eval was already 50,000 lines of C++.

**The critical tradeoff:** NNUE inference adds ~150–300 lines of code and requires careful implementation of incremental accumulator updates (the "efficiently updatable" part). Without incremental updates, you must recompute the full first layer for every position, which cuts your nodes-per-second dramatically. For a 4-hour build, **start with PeSTO and add NNUE only if you finish the core search with time to spare.**

Stockfish's own `.nnue` weights are technically downloadable from `tests.stockfishchess.org/nns`, but Stockfish's current architecture (HalfKAv2, 3072×2→8→32→1 with king buckets and output buckets) is far too complex to reimplement in 1–2 hours. The older HalfKP 256×2→32→32→1 architecture is simpler but still has 40,960 features per perspective. The community-standard `(768→N)x2→1` architecture is dramatically easier to implement.

---

## Why AlphaZero-style is a dead end on CPU

AlphaZero trained on **5,000 TPUs** for self-play generation plus **64 TPUs** for network training, reaching superhuman level in 4 hours *on that hardware*. Scaling this to a single CPU gives an estimated training time measured in thousands of years. Even Leela Chess Zero, the open-source reproduction, has trained for years across thousands of volunteer GPUs and remains slightly weaker than Stockfish.

Lc0 on CPU is described as "slow as turtles"—roughly **400 Elo weaker** than its GPU version, achieving only hundreds of nodes per second versus tens of thousands on GPU. Pure MCTS without a neural network is **~700–800 Elo weaker** than alpha-beta with a handcrafted evaluation function in chess, based on Scorpio engine tests. The advantage of MCTS only manifests when paired with a strong policy/value network, which requires GPU training.

**For CPU-only, time-constrained development, alpha-beta with good search heuristics dominates every alternative architecture.**

---

## The recommended 4-hour development plan

The optimal strategy splits into two tiers: a guaranteed-deliverable baseline and an ambitious stretch goal.

**Tier 1 — Guaranteed baseline (~2,000–2,200 Elo, ~3 hours):**

- **Minutes 0–30:** Project setup. `cargo init`, add `chess = "3.2"` dependency. Implement minimal UCI protocol (`uci`, `isready`, `position`, `go`, `quit`, `bestmove`). Test with a GUI like CuteChess or Arena.
- **Minutes 30–70:** Core search. Negamax with alpha-beta pruning, iterative deepening, basic time management (use 1/30th of remaining time per move). This alone plays legal chess.
- **Minutes 70–90:** Quiescence search. At leaf nodes, continue searching captures until the position is quiet. This eliminates gross tactical blunders.
- **Minutes 90–120:** PeSTO evaluation. Copy the tapered piece-square tables and material values. Implement game-phase calculation. The engine now has positional understanding.
- **Minutes 120–150:** MVV-LVA move ordering. Score captures by victim value minus attacker value. Sort moves before searching. This dramatically speeds up search.
- **Minutes 150–190:** Transposition table. Allocate a fixed-size hash table (64–256 MB), store Zobrist key + depth + score + best move + bound type. Use the TT best move as the first move to try at each node.
- **Minutes 190–210:** Null move pruning and killer moves. Two high-value features with compact implementations.

**Tier 2 — Stretch goal (~2,500–2,750 Elo, remaining time):**

- **Minutes 210–240:** Late move reductions. After searching the first few moves at full depth, reduce later moves by `1 + ln(depth) × ln(moveNumber)` plies.
- **Minutes 240–270:** NNUE inference. Implement the `(768→128)x2→1` forward pass, embed pre-trained weights from Frozenight or similar, replace PeSTO eval.
- **Minutes 270–300:** Testing, bug fixes, edge cases (checkmate scoring, stalemate detection, draw by repetition via the `chess` crate's `Game` struct).

**Fallback if behind schedule:** Skip NNUE entirely and add aspiration windows + check extensions instead. A well-tuned alpha-beta engine with PeSTO at **~2,200 Elo** is still an impressive 4-hour result.

---

## Key resources to bookmark before starting

The Rust ecosystem for chess engine development is mature enough to support rapid prototyping. The most valuable resources, ordered by immediate utility:

- **Chess Programming Wiki** (chessprogramming.org) — The authoritative reference for every algorithm mentioned above. Start with the Alpha-Beta, Iterative Deepening, and Evaluation pages.
- **Rustic Chess tutorial** (rustic-chess.org) — Step-by-step Rust chess engine book covering UCI, PSTs, search, and move ordering. The only complete Rust-specific tutorial.
- **Frozenight source** (github.com/MinusKelvin/frozenight) — MIT-licensed NNUE engine using `cozy-chess`. Clean reference for Rust NNUE inference. Network architecture evolved from 768→16x2→1 to 768→384x2→1 across versions.
- **Carp source** (github.com/dede1751/carp) — Explicitly didactic Rust engine with NNUE. Three clean Cargo workspaces (Chess, Engine, Tools).
- **dogeystamp's NNUE tutorial** (dogeystamp.com/chess6/) — Excellent beginner walkthrough of implementing NNUE from scratch with quantized integer arithmetic.

---

## Conclusion

The strongest engine achievable in 4 hours on CPU follows a clear formula: **delegate move generation to a library, implement search depth-first by Elo impact, and use pre-trained neural network weights rather than training your own.** The `chess` crate eliminates the entire board representation layer. PeSTO tables provide a strong evaluation baseline with 20 minutes of copy-paste work. The core search loop—alpha-beta, iterative deepening, quiescence, transposition tables, null move pruning, and LMR—is where most Elo lives, and each feature builds naturally on the previous one.

The key insight is that **search quality dominates evaluation quality** in alpha-beta engines. Stockfish evaluates positions 1,500× faster than Leela Chess Zero yet still wins their matches ~57–43. For your engine, every optimization that lets you search one ply deeper adds 50–70 Elo. Spend your time on search, not on crafting elaborate evaluation terms. If you reach NNUE integration, you'll gain another 500–700 Elo over PeSTO—but only if the underlying search is already solid. A realistic target of **2,000–2,500 CCRL Elo** from a 4-hour build would place your engine comfortably above most amateur human players and many older commercial chess programs.