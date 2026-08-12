# Motor de ajedrez en Rust solo-CPU con componentes aprendidos y diseño eficiente

## Resumen ejecutivo

Construir un motor de ajedrez funcional en una ventana de desarrollo corta es realista si priorizas un núcleo clásico (generación de movimientos + búsqueda alpha‑beta con profundización iterativa) y dejas el aprendizaje (entrenamiento de una red) como “fase 2”. La razón es que, incluso con datos listos, el entrenamiento fiable (curación de dataset, extracción de *features*, *labels* consistentes, validación y *tuning*) tiende a consumir más horas que la implementación de un motor clásico mínimo. En motores competitivos modernos en CPU, el salto grande suele venir de mejorar la evaluación y del *move ordering*; el ejemplo más visible es la adopción de evaluaciones tipo NNUE (redes “updatables” e INT8/INT16) dentro de un buscador alpha‑beta/PVS. citeturn5view0turn5view2turn4search12

Para un prototipo en 3.5–4 horas, la recomendación de máxima probabilidad de éxito es: motor UCI básico + alpha‑beta (negamax) + quiescence + transposition table + heurísticas de ordenación (hash move, MVV‑LVA, killer, history) + evaluación artesanal simple (material + PSQT con *tapered eval*). Estas piezas están ampliamente documentadas, se integran bien en Rust y funcionan bien en CPU sin necesidad de IA. citeturn9search0turn9search1turn9search2turn11search0turn11search3turn18search3turn18search9

Para incorporar componentes aprendidos sin GPU, el “punto dulce” práctico suele ser un híbrido: búsqueda clásica + evaluación pequeña (MLP/NNUE‑like) cuantizada. NNUE está diseñada explícitamente para inferencia de baja latencia en CPU mediante cuantización e incrementalidad; los documentos de Stockfish describen principios (entradas dispersas, cambios pequeños entre evaluaciones, inferencia entera) y por qué redes profundas *batching‑friendly* no encajan con el requisito de “millones de evaluaciones por segundo por hilo”. citeturn5view2turn5view0turn11search21

En datos, tienes dos ventajas enormes para CPU‑only: (1) bases masivas de partidas en PGN comprimidas con Zstandard y publicadas en dominio público (CC0) por Lichess; y (2) un dataset gigantesco de posiciones ya evaluadas por Stockfish (JSONL.zst) con FEN, profundidad, nodos y PVs, ideal para supervisión/destilación “maestro‑alumno” sin tener que generar etiquetas tú mismo. citeturn13view0

---

## Hoja de ruta del prototipo

La meta aquí es que en ~4 horas tengas: un binario UCI que acepta `position`/`go`, juega movimientos legales de forma estable, pasa *perft* básico y se puede enfrentar a otros motores en herramientas estándar. UCI es el protocolo de facto para conectar motor↔GUI y para automatizar matches; existen especificaciones públicas y también crates en Rust que te quitan trabajo de *parsing/serialization*. citeturn18search3turn18search6turn18search9turn12search0turn12search4

```mermaid
gantt
    title Prototipo (ventana corta) - enfoque mínimo viable
    dateFormat  HH:mm
    axisFormat  %H:%M

    section Núcleo UCI
    Bucle stdin/stdout + comandos básicos     :a1, 00:00, 00:25
    position / go / stop / quit              :a2, after a1, 00:25

    section Tablero y movimientos
    Representación + make/unmake             :b1, after a2, 00:40
    Generación legal (o integrar crate)       :b2, after b1, 00:40
    Perft + casos base                         :b3, after b2, 00:20

    section Búsqueda
    Iterative deepening + negamax alpha-beta  :c1, after b3, 00:35
    Quiescence (captures)                     :c2, after c1, 00:20
    TT + Zobrist + ordenación básica          :c3, after c2, 00:35

    section Evaluación y pulido
    Eval material + PSQT (tapered)            :d1, after c3, 00:25
    Bench + perfil rápido                     :d2, after d1, 00:20
```

La secuencia prioriza correctitud y “fuerza mínima” antes que micro‑optimizaciones. *Perft* es el detector clásico de bugs en movegen/make‑unmake; si *perft* falla, nada de lo demás es confiable. citeturn18search0turn18search4

### Checklist priorizado con resultados esperados

| Prioridad | Paso concreto | Resultado esperado (observable) | Fuentes guía |
|---|---|---|---|
| P0 | Implementar motor UCI mínimo (`uci`, `isready`, `ucinewgame`, `position`, `go movetime`, `stop`, `quit`) | Se conecta a una GUI o a un orquestador y responde correctamente; imprime `bestmove ...` | UCI spec y resúmenes citeturn18search6turn18search9turn12search0 |
| P0 | Tablero + `make/unmake` + generador de movimientos legales (o usar una librería “movegen”) | Desde FEN inicial genera 20 movimientos legales; no produce ilegales | shakmaty/cozy-chess (movegen), CPW bitboards citeturn2search1turn2search0turn18search19 |
| P0 | *Perft* para depurar | *Perft* coincide con nodos conocidos para profundidad baja (p.ej., inicio a 1–3) | Perft y perft-results citeturn18search0turn18search4 |
| P1 | Negamax alpha‑beta + profundización iterativa | A igual `movetime`, el motor juega estable y mejora con más tiempo | Aspiration/iterative deepening (conceptos) citeturn9search1turn9search0 |
| P1 | Quiescence “captures only” con *stand pat* | Menos “horizon blunders” en tácticas simples; eval no explota en hojas inestables | Quiescence Search citeturn9search0 |
| P1 | Zobrist + transposition table (TT) | Repite menos trabajo; nodos/tiempo bajan en posiciones repetitivas | Zobrist Hashing citeturn9search2turn9search33 |
| P1 | Ordenación: hash move, MVV‑LVA, killer, history | Profundiza más a mismo tiempo; más cutoffs | MVV‑LVA, killer, history citeturn9search26turn9search9turn9search3 |
| P2 | Evaluación artesanal: material + PSQT con *tapered eval* | Juega “humano razonable” en aperturas; menos errores posicionales obvios | PSQT y tapered eval citeturn11search0turn11search3 |
| P2 | Bench + perfil (flamegraph/cargo‑flamegraph) | Identificas hotspots (normalmente movegen, TT, eval, make/unmake) | Rust perf book + flamegraph citeturn3search7turn3search38 |

image_group{"layout":"carousel","aspect_ratio":"16:9","query":["chess bitboard diagram 64-bit representation","alpha beta pruning game tree diagram chess"],"num_per_query":1}

---

## Arquitecturas recomendadas en CPU y en Rust

Los tres grandes enfoques que pedías (clásica, híbrida, full‑NN) difieren sobre todo en: (a) coste de entrenamiento, (b) coste de inferencia por evaluación, y (c) complejidad de ingeniería para conseguir fuerza real en CPU. En CPU‑only, “full neural + MCTS estilo AlphaZero/Leela” es posible como proyecto de investigación, pero difícil como motor fuerte sin GPU o sin infraestructura distribuida. citeturn14search3turn5view3turn4search3

### Comparativa de arquitecturas

| Arquitectura | Qué es | Ventajas en CPU | Costes / riesgos | Recomendación |
|---|---|---|---|---|
| Búsqueda clásica + evaluación artesanal (HCE) | Alpha‑beta/PVS + eval lineal con *features* (material, PSQT, etc.) | Muy rápida por nodo; implementable en pocas horas; gran control y depuración clara | Subir ELO exige mucho *tuning* (Texel/SPSA) y añadir *features* con cuidado | Mejor opción para prototipo rápido citeturn11search4turn11search0turn8search0 |
| Híbrida: búsqueda clásica + red pequeña (NNUE‑like / MLP cuantizada) | Misma búsqueda, pero eval por red INT8/INT16 y/o incremental | Excelente relación fuerza/latencia si la red es pequeña y bien entrenada; diseñada para CPU | Entrenar bien requiere dataset/etiquetas y pipeline; ingeniería de cuantización/consistencia | Mejor opción para “1 semana” hacia un motor serio citeturn5view2turn5view0turn4search12 |
| Full neuronal + MCTS (AlphaZero/Leela‑style) | Red política+valor guía MCTS | Conceptualmente limpio; fuerte con mucho compute; menos heurística manual | Entrenamiento y datos de *policy* requieren enorme compute (a menudo distribuido) y tradicionalmente GPU; inferencia profunda penaliza CPU | No recomendado si tu restricción principal es CPU‑only + poco tiempo citeturn4search3turn14search3turn5view3 |

Notas clave:
- En motores CPU fuertes modernos, NNUE existe precisamente porque las redes profundas “tipo visión” no se evalúan suficientemente rápido en CPU sin batching; Stockfish documenta que su objetivo es latencia *ultra‑baja* por evaluación, con cuantización y entradas dispersas. citeturn5view2  
- Proyectos estilo Leela reconocen explícitamente que para entrenar “de verdad” se requiere una cantidad enorme de computación y, en general, infraestructura distribuida; además el propio proyecto recomienda GPU rápida para mejor rendimiento aunque exista modo CPU‑only. citeturn5view3turn4search14

---

## Diseño eficiente del motor en Rust

El rendimiento final en CPU casi siempre está limitado por: generación de movimientos, *make/unmake*, TT y evaluación (sobre todo si aprendes una red). La estrategia es diseñar datos cache‑friendly, minimizar asignaciones, y escribir búsqueda “bien ordenada” (si el orden de movimientos es malo, alpha‑beta se derrumba). citeturn9search1turn9search3turn10search6

### Representación y move generation

- **Bitboards (u64)** son la base típica en motores rápidos: un bit por casilla (64) y conjuntos por pieza/color; simplifican ataques y operaciones con bitwise. citeturn18search19turn18search1turn0search0  
- Para alfiles/torres (deslizantes), **Magic Bitboards** son un estándar de facto en motores bitboard modernos, indexando ataques precomputados con hashing perfecto. Si tu ventana es corta, puedes usar tablas precalculadas o una librería que ya lo implemente. citeturn18search1turn2search0turn12search3  
- En prototipo rápido, usar una crate de movegen puede ser óptimo:  
  - `cozy-chess` se posiciona explícitamente como movegen competitivo en rendimiento para motores. citeturn2search0turn12search3  
  - `shakmaty` ofrece movegen legal, FEN/SAN/UCI, estados de final y estructuras amigables (por ejemplo `MoveList` usa almacenamiento inline tipo ArrayVec). citeturn2search5turn2search1turn2search33  
  El coste es que pierdes control absoluto para micro‑optimizar y debes vigilar licencias/objetivos del proyecto.

**Perft como test primario:** implementa `perft(depth)` y valida contra posiciones conocidas; es la forma estándar de comprobar movegen/make‑unmake/castling/en‑passant/promotions sin ambigüedad. citeturn18search0turn18search4

### Búsqueda: alpha‑beta moderno (CPU)

Con CPU‑only, el “núcleo ganador” sigue siendo **iterative deepening + alpha‑beta/PVS + TT + quiescence + selectividad** (reducciones/podas). citeturn9search1turn9search0turn1search30turn1search31

Componentes recomendados (orden de implementación):

1. **Negamax alpha‑beta + iterative deepening**: permite “cortar” a tiempo y reutilizar el mejor movimiento previo como “aspiration guess”. citeturn9search1turn9search0  
2. **Aspiration windows**: reduce trabajo si el score real cae cerca del anterior; requiere re‑search si falla fuera de ventana. citeturn9search1turn9search12  
3. **Quiescence search**: evita evaluar posiciones tácticamente inestables (horizon effect) extendiendo con capturas (y a veces jaques/promos). citeturn9search0turn9search7  
4. **Transposition table + Zobrist hashing**: evita recalcular posiciones repetidas; Zobrist es el método clásico para claves de TT en ajedrez. citeturn9search2turn9search33  
5. **Move ordering** (crítico):  
   - *Hash move first* (de TT),  
   - capturas por **MVV‑LVA**,  
   - **killer moves** por ply,  
   - **history heuristic** para silenciosos. citeturn9search26turn9search9turn9search3turn9search30  
6. **Null‑move pruning**: prueba “pasar” turno con reducción R para provocar cutoffs; potente pero requiere cuidado en zugzwang/endgames. citeturn1search30turn1search31  
7. **LMR (Late Move Reductions)**: reduce profundidad en movimientos tardíos (bajo buen ordenamiento); ayuda mucho al factor de ramificación efectivo. citeturn1search31turn1search28  
8. Opcional: **MTD(f)** como alternativa a PVS/NegaScout para ciertos perfiles; está bien estudiado (Plaat). citeturn10academia41turn1search34

### Evaluación artesanal eficiente

Para prototipo, céntrate en lo que es rápido, incremental y suficientemente “sensato”:

- **Material** + **Piece‑Square Tables (PSQT)**: PSQT es rápida e incremental (se puede actualizar al hacer/deshacer movimientos), y es una base estándar. citeturn11search0turn11search4  
- **Tapered eval** (interpolar medio juego ↔ final): evita discontinuidades y mejora consistencia. citeturn11search3turn11search7  

En una semana, añade gradualmente: movilidad, estructura de peones y seguridad del rey, pero siempre midiendo impacto ELO. La propia taxonomía de evaluación clásica enumera estos términos como “siguientes capas” habituales. citeturn11search4turn11search40

### Tablebases y finales

- **Syzygy tablebases** permiten juego perfecto hasta 7 piezas; la práctica común es *probe* en finales y/o en búsqueda. El ecosistema Syzygy está ampliamente documentado y disponible públicamente. citeturn1search29turn1search25  
- En una ventana corta, úsalo como “modo análisis” opcional (si al menos integras la carga y probe). En prototipo, es aceptable dejarlo para el plan de 1 semana.

### Paralelismo CPU

Dos rutas realistas:
- **Hilo único primero** (más fácil depurar y medir).  
- **Lazy SMP** después: es un enfoque muy popular basado en TT compartida; varios hilos exploran con pequeñas diferencias y comparten entradas de TT. Es sorprendentemente eficaz en la práctica y está bien descrito como “shared hash table approach”. citeturn10search0turn10search6  

En Rust, para paralelismo de alto nivel, `rayon` es la biblioteca estándar de *data parallelism*, aunque en motores conviene a menudo un *thread pool* explícito para controlar tiempos y sincronización. citeturn10search3turn10search11

### Consejos de rendimiento y memoria específicos de Rust

- **Compila en `--release`** y ajusta perfiles: `opt-level`, `lto`, `codegen-units`, `panic=abort` (si tu distribución lo permite). Cargo documenta estos perfiles y el Rust Performance Book resume recomendaciones para maximizar velocidad (incluyendo `-C target-cpu=native` cuando no necesitas binaries universales). citeturn8search6turn8search16  
- **SIMD**: el módulo `std::simd` sigue marcado como experimental “nightly-only” en la documentación estándar; para un prototipo estable, depende de autovectorización del compilador o intrinsics bajo `std::arch` solo si realmente lo necesitas. citeturn8search31turn8search11  
- **Estructuras cache‑friendly**: TT como arreglo contiguo, entradas fijadas (p. ej. 16 bytes/entrada) y *replace scheme* simple; evitar `HashMap` en el camino caliente. Esto es práctica estándar en motores modernos y se alinea con el diseño de TT/Zobrist. citeturn9search2turn10search6  

---

## Componentes aprendidos y entrenamiento en CPU

Aquí el foco es: **cómo entrenar**, **qué datos usar**, **cómo preprocesar**, y **qué modelos son adecuados para CPU**.

### Fuentes de datos recomendadas

1. Dataset de partidas y posiciones de **entity["organization","Lichess","online chess server"]**  
   - Sus exportaciones se publican bajo **CC0** (dominio público) y vienen como `.pgn.zst`; además dan instrucciones de decompresión y *streaming* con `zstdcat` sin descomprimir todo en disco. citeturn13view0  
   - Crucialmente, existe un dump masivo de **posiciones evaluadas por Stockfish** (`lichess_db_eval.jsonl.zst`) con FEN, nodos, profundidad, PVs y centipawns/mate, actualizado con fecha explícita (dato valioso para reproducibilidad). citeturn13view0  

2. Base de partidas de **entity["organization","FICS","online chess server"]**  
   - Disponibles descargas por año/mes y categorías (blitz/lightning, >2000, etc.), con notas de cobertura histórica (desde 1999) y metadatos (p.ej. move times desde 2008). citeturn13view1  

3. PGNs semanales de **entity["organization","The Week in Chess","weekly chess pgn site"]**  
   - Publica un zip semanal con partidas recientes fuertes (vía TWIC); útil para un “corpus” de alta calidad aunque mucho menor que Lichess. citeturn13view2  

### Preprocesamiento y *feature engineering* práctico

**Opción A (rápida y general): tensor tablero “12×64” + turn + castling + ep**  
- Codifica 12 planos (6 piezas × 2 colores) en one‑hot sobre 64 casillas, más bits auxiliares (side to move, castling rights, en passant). Esto se alinea con la forma en que muchos modelos de ajedrez codifican el estado, aunque NNUE usa *features* mucho más dispersas. citeturn13view0turn5view2  

**Opción B (NNUE‑like): *feature indices* dispersos**  
- NNUE se apoya en entradas altamente dispersas (“0.1%” de activación en arquitecturas actuales) y en que la posición cambia poco por jugada; por ello, es natural representar entradas como índices activos en lugar de un vector denso. citeturn5view2turn4search12  

**Augmentations baratas y seguras (sin GPU):**
- **Simetrías del tablero**: espejado horizontal (`a↔h`) preserva legalidad y suele duplicar datos útilmente; también puedes aplicar “color flip” (rotación 180° + swap colores) si normalizas perspectiva.  
- **Normalización del target**: centipawns suelen recortarse (*clipping*) a un rango (p.ej. ±10 pawns) para estabilizar entrenamiento, o convertirse a probabilidad win/draw/loss si tienes etiquetas (Stockfish/Leela usan variantes de WDL en contextos distintos). La disponibilidad de `cp` y `mate` en el dump de evaluaciones obliga a definir una política clara de cómo mapear `mate` a un target numérico o a clases. citeturn13view0turn5view0  

### Métodos de entrenamiento comparados

| Método | Qué aprende | Datos necesarios | Ventajas | Limitaciones en CPU‑only |
|---|---|---|---|---|
| Supervisado “teacher labels” | Eval (y opcionalmente policy) imitando a un motor fuerte | Posiciones + evaluación (p.ej. `cp`, `mate`) | Muy directo; no requiere self‑play; puedes controlar profundidad/ruido | Si generas etiquetas tú, el coste es “motor fuerte × posiciones”; usando el dump de Lichess evitas ese coste citeturn13view0turn5view0 |
| Imitación (behavioral cloning) desde PGN | Policy aproximada de humanos (siguiente jugada) | Partidas PGN (estado→acción) | Barato y rápido; bueno para “apertura humana” | Problema de *covariate shift*; DAgger existe para mitigarlo en IL secuencial citeturn15search1turn15search17 |
| RL por self‑play tipo AlphaZero | Policy + value que optimizan resultado | Self‑play masivo + target de MCTS | Puede alcanzar fuerza superhumana sin datos humanos | Muy costoso: AlphaZero reporta superhuman en 24h pero con hardware especializado; proyectos open‑source dependen de computación distribuida citeturn4search3turn5view3turn4search14 |
| Destilación (knowledge distillation) | Estudiante pequeño imita a maestro grande o ensemble | Inputs + logits/outputs del maestro | Compresión de modelos; útil para bajar latencia en CPU | Necesitas correr el maestro para producir “soft targets”; requiere pipeline estable citeturn15search0turn15search4 |

Un matiz importante: incluso en el ecosistema Leela se recalca que entrenar solo con partidas humanas (SL) suele perder fuerza respecto a RL con datos de policy (por ejemplo, se menciona que sin ciertos datos de policy, SL puede quedar sustancialmente por detrás). Esto es un aviso útil si consideras “full neural” en CPU y solo tienes PGNs. citeturn4search30turn14search3

### Modelos adecuados para CPU y tamaños sugeridos

**Recomendación principal (CPU‑only): MLP pequeño o NNUE‑like cuantizado**

NNUE describe explícitamente que:
- la cuantización (pasar de float a enteros) es central para el rendimiento,  
- se usan int8/int16 para aprovechar CPUs modernas,  
- redes suelen ser poco profundas (2–4 capas) y con gran capacidad concentrada en la primera capa dispersa. citeturn5view2turn11search41

Sugerencias prácticas de arquitectura (para que sean entrenables en CPU y fáciles de desplegar):

| Tipo | Arquitectura sugerida | Tamaño orientativo | Target | Comentarios CPU |
|---|---|---:|---|---|
| MLP denso (tablero 12×64) | Input 768(+extras) → 256 → 64 → 1, activación ReLU/ClippedReLU | ~200k–250k params | `cp` recortado | Entrena rápido en CPU; inferencia más lenta que NNUE si evalúas millones/s, pero aceptable en prototipos |
| NNUE‑like (disperso) | FeatureTransformer (sparse) → 2–3 capas pequeñas | depende del feature set | `cp`/WDL | Más ingeniería; mejor latencia por eval si aplicas incrementalidad y cuantización citeturn5view2turn5view0 |
| CNN poco profunda | 12 planes 8×8 → conv 3×3 (32ch) × N → head value | 0.5–2M params | value/policy | CNN suele ser más pesada en CPU sin kernels optimizados; también complica export/quant |
| Transformer ligero | Embedding por casilla/pieza + 2–4 capas atención | 1–10M params | policy/value | Hay literatura reciente mostrando transformadores competitivos con codificación posicional potente, pero no es “camino rápido” para CPU‑only sin infra de entrenamiento y optimización citeturn14search0turn14search1 |

### Toolchains en Rust para entrenamiento e inferencia

Tu restricción CPU‑only + Rust sugiere separar **entrenamiento** e **inferencia**: entrenar donde sea más conveniente (a menudo Python/PyTorch por ecosistema), exportar ONNX, e inferir en Rust con runtimes sólidos. Aun así, hay opciones nativas en Rust.

| Herramienta (Rust) | Rol | Entrenamiento | Inferencia CPU | Dependencias | Observaciones |
|---|---|---|---|---|---|
| `ndarray` | Núcleo numérico | Manual (tú implementas backprop) | Sí | Puras crates | Buen para prototipos matemáticos, pero entrenar redes “a mano” consume tiempo citeturn3search2turn3search6 |
| `tch-rs` (`tch`) | Bindings de PyTorch/libtorch | Sí | Sí | libtorch (C++) | Muy potente; también expone JIT para modelos guardados desde PyTorch citeturn2search2turn2search6turn2search14 |
| `burn` | Framework DL nativo Rust | Sí | Sí | Backends varios | Enfatiza rendimiento/portabilidad y tiene secciones de entrenamiento/inferencia y cuantización citeturn2search3turn2search7 |
| `candle` | Framework ML Rust (Hugging Face) | Sí (limitado vs PyTorch) | Sí | Rust (y opcional GPU) | Foco en rendimiento y facilidad; útil si quieres mantenerlo “todo Rust” citeturn16search8turn16search0 |
| `tract-onnx` | Runtime ONNX en Rust | No | Sí | Rust puro | Carga y ejecuta ONNX; buena opción de despliegue CPU citeturn3search0turn3search8 |
| `onnxruntime` / `ort` | Wrapper ONNX Runtime | No (en wrapper clásico) / sí (según wrapper) | Sí | ONNX Runtime (C) | `onnxruntime` indica foco en inferencia y que training no está soportado; `ort` es un wrapper moderno y activo citeturn3search9turn3search25turn3search29 |

Para cuantización ONNX (INT8), la documentación oficial de ONNX Runtime ofrece APIs Python para convertir FP32→INT8 (dinámica o estática). Esto encaja bien con: entrenar FP32, exportar ONNX, cuantizar, e inferir en Rust. citeturn14search17turn3search9

---

## Evaluación, pruebas, y optimización de despliegue

### Medición de fuerza (ELO) y *self-play* de prueba

En motores, el ELO sin “campo de referencia” es poco informativo: necesitas matches contra oponentes conocidos y un sistema de rating.

- Para ejecutar matches automáticos: `cutechess-cli` y `c-chess-cli` son herramientas estándar; Cute Chess mantiene ambos (GUI y CLI) y `c-chess-cli` puede generar PGN con distintos niveles de verbosidad, incluyendo un modo “headers+resultado” útil para rating tools. citeturn7search14turn7search9turn7search0  
- Para estimar ratings a partir de PGNs:  
  - BayesElo (Rémi Coulom) lee PGN y produce estimaciones ELO. citeturn7search6turn7search7  
  - Ordo es otro programa de rating con enfoque similar (rating global consistente). citeturn7search1  

Sobre pruebas secuenciales (SPRT) y estadística de matches, ChessProgramming documenta el enfoque y su uso en testing de motores; Stockfish/Fishtest es un referente práctico de infraestructura y tuning estadístico (incluyendo SPSA). citeturn7search21turn8search10turn8search1

### Tests de correctitud y rendimiento

- **Correctitud de reglas**: *Perft* (y perft‑results) es tu mejor “guardarraíl”. citeturn18search0turn18search4  
- **Benchmarks micro**: usa `criterion` para aislar movegen, make/unmake, TT probe y eval (idealmente por posición fija y por lote). La combinación `criterion` + `pprof` se usa para flamegraphs in‑process; además `cargo-flamegraph` es una herramienta estándar recomendada en el Rust Performance Book. citeturn3search7turn3search3turn3search38  

### Optimización de despliegue

- **Flags de compilación/perfiles**: Cargo documenta perfiles (`opt-level`, `lto`, `codegen-units`, etc.) y el Rust Performance Book resume configuraciones típicas para maximizar velocidad. citeturn8search6turn8search16  
- **SIMD y kernels**: si avanzas a NNUE‑like o a inferencia intensiva, kernels de matmul INT8/packing pueden dominar. En Rust, hay crates de matmul y kernels (p.ej. `matrixmultiply` documenta microkernels y soporte x86/AArch64; existen también implementaciones INT8 en crates especializados), pero integrar esto bien es trabajo “semana 2”. citeturn16search26turn16search2  
- **Serialización**: para guardar redes/parametrías/TT seeds/config, el stack típico es `serde` + formato binario (`bincode` o `postcard`). `postcard` se orienta a no_std y entornos restringidos; `serde` documenta el modelo de serialización y su ecosistema. citeturn17search9turn17search2turn11search30  

---

## Plan de una semana y recursos de estudio

### Plan de una semana para subir fuerza de forma medible

| Bloque | Objetivo | Entregable medible | Base técnica |
|---|---|---|---|
| Días 1–2 | Estabilizar motor clásico | Pasa perft en posiciones clave; matches sin cuelgues | Perft + TT/Zobrist + quiescence citeturn18search0turn9search2turn9search0 |
| Días 2–3 | Mejorar selectividad y orden de jugadas | +profundidad efectiva con mismo tiempo; menos nodos | Killer/history/MVV‑LVA + aspiration + null‑move + LMR citeturn9search9turn9search3turn1search30turn1search28 |
| Días 3–4 | Pipeline de testing ELO | Script de matches con PGN + rating (BayesElo u Ordo) | Cute Chess / c-chess-cli + BayesElo/Ordo citeturn7search14turn7search9turn7search6turn7search1 |
| Días 4–5 | Tuning automático de HCE | Ajuste PSQT/material por Texel tuning (offline) | Texel’s method + Automated tuning/Stockfish tuning lore citeturn8search0turn8search29turn8search14 |
| Días 5–7 | Híbrido con evaluador pequeño | Eval nueva (MLP/NNUE‑like) entrenada y conectada; mejora ELO vs baseline | NNUE principios + dataset Lichess eval (Stockfish labels) citeturn5view2turn13view0turn5view0 |

### Crates, librerías y proyectos en Rust para estudiar

A continuación tienes una selección “alta señal” (motor, UCI, PGN, ML, inferencia). Las referencias enlazan a fuentes primarias (docs.rs, crates.io, repos oficiales).

**Movegen / reglas / formatos**
- `cozy-chess` (movegen rápido; objetivo explícito de rendimiento competitivo). citeturn2search0turn12search3  
- `shakmaty` (movegen legal + FEN/SAN/UCI + estados de final; buena ergonomía). citeturn2search5turn2search1  
- `pgn-reader` (PGN streaming no‑alloc y rápido). citeturn12search6turn12search2  
- `rpgn` (parser PGN de más alto nivel encima de shakmaty + pgn-reader). citeturn12search22turn12search26  

**UCI**
- `vampirc-uci` (parser/serializer UCI) y `vampirc-io` (I/O de mensajes). citeturn12search4turn12search16turn12search0  

**Motores Rust como referencia**
- `Inanis` (motor UCI en Rust con multithreading y Syzygy; útil para ver estructura completa; las cifras de fuerza son auto‑reportadas por el proyecto). citeturn12search1  
- `FabChess` (motor UCI en Rust; con wiki). citeturn12search36  
- `timecat-rs` (motor UCI en Rust que menciona NNUE; úsalo como mapa conceptual, no como “verdad” de implementación sin auditar). citeturn12search5  
- “Rustic” (libro/proyecto educativo de motor en Rust; valioso para entender decisiones paso a paso). citeturn12search31turn9search11  

**ML / entrenamiento / inferencia**
- `tch` (PyTorch/libtorch bindings). citeturn2search2turn2search6  
- `burn` (DL framework Rust, con entrenamiento e inferencia). citeturn2search3turn2search7  
- `candle` (framework Rust de Hugging Face). citeturn16search8turn16search16  
- `tract-onnx` (ONNX en Rust). citeturn3search0turn3search8  
- `ort` (wrapper moderno de ONNX Runtime). citeturn3search25turn3search29  

**Infra/CLI/serialización**
- `clap` (CLI). citeturn17search3turn17search20  
- `serde` + `bincode` o `postcard` (serialización). citeturn17search9turn11search30turn17search2  
- `zstd` (para `.zst` de Lichess en tu pipeline). citeturn17search11turn13view0  

### Workflows y comandos de ejemplo para entrenamiento

Los siguientes flujos son “plantillas” (no hace falta ejecutarlos tal cual). Están alineados con datos reales disponibles y con prácticas comunes de despliegue Rust (ONNX + runtime). El dump de evaluaciones de Lichess trae FEN + `cp/mate` + profundidad/nodos/PVs; es ideal para entrenar una red de evaluación por supervisión/destilación sin generar etiquetas tú. citeturn13view0turn5view0

**Supervisado con Lichess eval (teacher labels ya hechos)**

```bash
# 1) Descarga lichess_db_eval.jsonl.zst (ver página de Lichess open database)
# 2) Stream sin descomprimir completo: sample de 5M líneas
zstdcat lichess_db_eval.jsonl.zst | head -n 5000000 > sample_eval.jsonl

# 3) Preprocesa: FEN -> features (p.ej. 12x64) y target cp (clipped)
python prep_eval_dataset.py \
  --in sample_eval.jsonl \
  --out train.npz \
  --clip_cp 1000 \
  --drop_mate_positions true \
  --symmetry_flip true

# 4) Entrena MLP pequeño en CPU
python train_mlp_eval.py \
  --data train.npz \
  --model "mlp_768_256_64_1" \
  --epochs 5 \
  --batch_size 4096 \
  --lr 1e-3 \
  --num_workers 8 \
  --device cpu

# 5) Exporta a ONNX para inferir en Rust
python export_onnx.py --checkpoint mlp.pt --out eval.onnx

# 6) Cuantiza a INT8 con ONNX Runtime (dynamic quant)
python -m onnxruntime.quantization.quantize_dynamic \
  --model_input eval.onnx \
  --model_output eval.int8.onnx \
  --weight_type QInt8
```

La cuantización FP32→INT8 está soportada via APIs Python en ONNX Runtime (y es una estrategia típica para bajar latencia/huella en CPU). citeturn14search17turn3search9

**Self-play “ligero” para generar posiciones y luego etiquetar con un maestro (CPU‑only)**

Esto no es AlphaZero real (eso requiere policy/MCTS y mucho compute), pero sí sirve para:
- generar diversidad de posiciones (tu motor vs sí mismo),
- y luego etiquetar con Stockfish (o con el propio dump de Lichess si prefieres). citeturn4search3turn5view0turn13view0

```bash
# 1) Genera partidas self-play en PGN con c-chess-cli (tu motor UCI contra sí mismo)
# (El propio c-chess-cli documenta niveles de verbosidad PGN.)
c-chess-cli \
  -engine cmd=./tu_motor name=You \
  -engine cmd=./tu_motor name=You2 \
  -each tc=0.1+0.01 \
  -games 2000 \
  -pgn selfplay.pgn 1

# 2) Extrae posiciones (FEN) de selfplay.pgn y etiqueta con Stockfish a profundidad fija
python label_with_stockfish.py \
  --pgn selfplay.pgn \
  --out labeled.jsonl \
  --stockfish ./stockfish \
  --depth 14 \
  --threads 8 \
  --hash 1024
```

`c-chess-cli` puede producir PGNs utilizables por BayesElo/Ordo y es una pieza común en pipelines de testing/entrenamiento (aparece también en scripts del entrenador NNUE de Stockfish). citeturn7search9turn5view1turn5view1

### Hiperparámetros recomendados (CPU‑friendly) para empezar

Para un MLP de evaluación (input denso 768):

- Loss: **Huber** o MSE sobre `cp` recortado (±1000 cp).  
- Opt: Adam, lr 1e‑3, batch 2048–8192 (dependiendo RAM), epochs cortas (3–10) con *early stopping*.  
- Regularización: weight decay 1e‑5, *gradient clipping* 1.0.  
- Dataset: empieza pequeño (1–5M posiciones) aunque el corpus sea enorme; escalar después. El dataset de Lichess eval existe en cientos de millones de posiciones, así que muestrear es normal y reproducible (guarda seeds). citeturn13view0  

Para NNUE‑like, empieza por replicar un esquema muy simple (pocas capas, activaciones simples tipo ClippedReLU) porque NNUE remarca que las capas deben ser implementables eficientemente en dominio entero y que la cuantización es clave. citeturn5view2