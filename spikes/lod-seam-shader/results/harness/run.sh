#!/bin/bash
# E3 H2: four variants of the rough-terrain poses on the RTX.
cd /c/DEV/Serious-Planet-Builder/.claude/worktrees/agitated-cohen-5190bf
E=./target/release/planet.exe
O=C:/DEV/SeriousPlanetData/tmp/explorer-e2/e3
run() { # name detail fixed
  if [ -n "$3" ]; then export PLANET_SPIKE_FIXED_NORMAL_M=$3; else unset PLANET_SPIKE_FIXED_NORMAL_M; fi
  PLANET_SPIKE_ROUGH=1 PLANET_SPIKE_MASK=1 $E test-render --scene material-bench --poses $O/poses-detail-$2.toml --out-dir $O/$1 --size 1280x720 --adapter hardware --no-shadow-march 2>&1 | tail -3
}
run A-default-detail on ""
run B-fixed25-detail on 25
run C-default-nodetail off ""
run D-fixed25-nodetail off 25
echo ALL-DONE
