## MODIFIED Requirements

### Requirement: VIEW-062 The erosion options of the viewer
The viewer SHALL take `--erosion on|off` (off by default: nothing changes, no key, id or golden) and, only with `on`, `--erosion-store DIR` (the folder of a region commit: the one that holds its commit record, or its `tiles/`; the world's store when not given) and `--erosion-unchecked`; `--erosion-face-res` and `--erosion-res` (the legacy layer store's shape) are refused naming ADR 0135. The options SHALL be refused outside the viewer and the stills of the product path (`test-render --scene capture-stills`, which draws the layer as the viewer does), and without `on`; there is no definition key.

Verify: A
Status: active
Source: Planner 2026-11-04 (inbox #56 item 1b), owner 2026-11-04 (integrated preview), GEN-112

#### Scenario: Options
- **WHEN** the options are parsed, and given without `--erosion on` or outside the viewer
- **THEN** the defaults are off, bad values are refused, the two removed shape options are refused naming ADR 0135, and the options without `on` are refused

### Requirement: VIEW-063 The viewer refuses a layer that does not fit its world
`--erosion on` SHALL be refused, naming the problem, without `--store`, with a field that is not an eroded one, with a relief scale other than 1 or a sea other than at 0 m (what the layer was carved on), over a folder with no commit record (naming the commit file and that the legacy layer store is retired, ADR 0135), over a commit whose keys are not the ones this build forms from its spec (the refusal names both, STRM-083), and over a store that holds the legacy generator's bake unless `--erosion-unchecked` is given.

Verify: A
Status: active
Source: Planner 2026-11-04 (the layer must land on the surface it was carved on), STRM-065

#### Scenario: Refusals
- **WHEN** a stored world is opened with `--erosion on` without a store, with a field that is not an eroded one, over a folder with no commit record, over a legacy store without `--erosion-unchecked`, and over definitions with relief scale 1.5 and a sea at 100 m
- **THEN** each is refused with its reason

### Requirement: VIEW-064 The viewer says the layer is on
With the layer on, the terrain's implementation id SHALL be the layered field's (`cpu-erosion-v2+band+layer`: the default field is upgraded to the C1 base the layer is read over), `describe()` and the log of the run SHALL name the layer's folder and its commit, the seed, the coast fade and the sea level, and the title SHALL carry "erosion layer". A repro bundle records that id, so a replay without the layer meets another id.

Verify: A
Status: active
Source: Planner 2026-11-04 (log what is on), CON-05 to CON-08

#### Scenario: What is on
- **WHEN** the layer of a commit is opened over a stored world, and over a world whose field is not an eroded one
- **THEN** the id is the C1 layered field's and differs from the plain world's, `describe()` names the layer, the field moves land heights, and the other world is refused (the log line and the title are set from the same state and are not asserted in tier A)

### Requirement: VIEW-065 The viewer shows the world a store records
The viewer, `generate --plan-check` and `generate --coarse-horizon` SHALL open the world a store records (STRM-073): a class-source store as the class world, a legacy store as the legacy one, a store of both bakes only with `--class-source` or `--legacy-source` (refused naming both bakes otherwise). The viewer's title SHALL name the field source (`class source` or `legacy source`) and, with the erosion layer on, `erosion layer`; the log of the run SHALL print the world's description, which names the class source when it is one (a legacy world's description is what it was: the perf logs record it as the measured field, TEST-012).

Verify: A
Status: active
Source: Owner 2026-11-04 (the integrated preview: the viewer must show the class-source world), STRM-073, STRM-074, inbox #59

#### Scenario: The recorded world
- **WHEN** a class-source store, then a store of both bakes, are opened by the viewer's terrain, by the plan check and by the coarse horizon, with and without the options
- **THEN** the class store opens as the class world and says `class source`, the store of both is refused naming both bakes and opens with either option, the plan check and the horizon do not find "no bake" in a class store, and the title's world label names the source and the layer (the drawn title is tier D)

### Requirement: VIEW-066 --channels is refused until a reader fills the driver block from the commit's channels
The viewer and the stills SHALL take `--channels on|off` (off by default). `on` SHALL be refused without `--erosion on`, and refused over a commit naming the folder and that no reader fills the driver block from the kind 21 channels (STRM-088) yet; the baked channels of the legacy layer store (kinds 14 and 15, which GEN-119's block was filled from) are retired (ADR 0135). The default look's picture SHALL not change (GEN-073).

Verify: A
Status: active
Source: planner inbox #65 (2026-11-05), ground-channels-2b, VIEW-062, GEN-119

#### Scenario: The option
- **WHEN** `--channels on` is given without `--erosion on`, with a bad value, and over a commit
- **THEN** the first two are refused naming the option and the third naming the commit's folder
