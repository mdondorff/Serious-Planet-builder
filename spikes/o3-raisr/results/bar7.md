# D1 bar 7 (reported only, no calibration): the 102 m step read of the decoded slope spectrum, 2026-12-03 (spikes lane)
Tool: `crates/app/examples/step_read.rs` (`cargo xtask heavy target/release/examples/step_read.exe COMMIT_DIR`, one process a variant): five windows a region (the region's centre and the centres of its four quarters), each 256 x 256 samples at 8 samples a 102 m cell (12.7 m: Nyquist 25 m), 32 cells a side, so the lattice's frequency is the integer bin 32 and its second harmonic (51 m) bin 64. Slope = central difference of the decoded heights; both components Hann-windowed; `P(kx, ky) = |Gx|^2 + |Gy|^2`. Peak = the largest `P` in a 3 x 3 neighbourhood of the four bins (+-32, 0) and (0, +-32); background = the median `P` of the annulus 24 to 40 (harmonic: 56 to 72) beyond 3 bins of an axis; ratio = peak / background (1: no peak). A window with more than 10 % sea is not read (the coast keeps two). The bench: S-Erosion-2's four bakes, rivers off, seed 14. Variants as the round-1 switches of `spike/o3-upscale` (explorer's round-2 switches are not pushed): E1 `PLANET_SPIKE_O3_ICBI=1 PLANET_SPIKE_O3_WARP=1`, E3p `KERNEL4=1 CREASE=6 PIN=1`, E2 `RAISR=1`, E2c `RAISR=1 CREASE=6`.

## Median ratio over the windows read, 102 m lattice peak / 51 m harmonic (windows read)
| variant | alpine (windows read) 102 m / 51 m | hills (windows read) 102 m / 51 m | piedmont (windows read) 102 m / 51 m | coast (windows read) 102 m / 51 m |
|---|---|---|---|---|
| main | 39.1 / 6.6 (5) | 13.8 / 9.2 (5) | 80.5 / 29.0 (5) | 19.2 / 92.2 (2) |
| E1: ICBI + warp (round 1) | 26.9 / 7.2 (5) | 12.7 / 6.3 (5) | 69.6 / 17.0 (5) | 12.9 / 86.2 (2) |
| E3p: kernel4 + creases 6 + pin (round 1) | 7.3 / 4.2 (5) | 5.5 / 4.8 (5) | 11.5 / 9.2 (5) | 9.9 / 85.0 (2) |
| E2: learned read (RAISR, K7 round) | 53.9 / 8.2 (5) | 59.8 / 15.4 (5) | 73.1 / 35.2 (5) | 115.7 / 79.3 (2) |
| E2c: E2 + creases 6 | 54.0 / 8.4 (5) | 59.8 / 15.4 (5) | 73.1 / 35.2 (5) | 115.7 / 79.3 (2) |
| E1 round 2: ICBI2 + warp 300 m / 26 m | 13.2 / 3.8 (5) | 8.7 / 5.1 (5) | 14.9 / 9.4 (5) | 14.5 / 82.8 (2) |
| E3 round 2: kernel4 mix 0.5 + creases 6 tap 30 steered + pin | 16.2 / 3.9 (5) | 8.9 / 6.6 (5) | 52.1 / 16.4 (5) | 14.0 / 88.7 (2) |
| E3p + fast steering (STEER_L=2; the flown set) | 7.0 / 4.0 (5) | 5.5 / 4.8 (5) | 9.4 / 5.3 (5) | 9.9 / 85.0 (2) |
| E3 round 2 + fast steering (STEER_L=2; the flown set) | 18.7 / 4.0 (5) | 8.9 / 6.6 (5) | 52.4 / 16.7 (5) | 14.0 / 88.7 (2) |

## The peak's own power (the 102 m peak, `P` units of (m/m)^2), per window
| region | window | rms slope main | 102 m peak power main / E1 / E3p / E2 / E2c |
|---|---|---|---|
| alpine | centre | 0.407 | 5.30e+3 / 3.53e+3 / 6.48e+2 / 6.49e+4 / 6.44e+4 / 1.06e+3 / 1.97e+3 / 9.13e+2 / 1.81e+3 |
| alpine | nw | 0.430 | 1.48e+4 / 6.96e+3 / 1.16e+3 / 2.03e+4 / 1.93e+4 / 6.10e+3 / 5.60e+3 / 1.16e+3 / 5.61e+3 |
| alpine | ne | 0.198 | 2.04e+3 / 1.51e+3 / 2.28e+2 / 1.27e+4 / 1.27e+4 / 1.47e+3 / 8.84e+2 / 2.98e+2 / 8.45e+2 |
| alpine | sw | 0.168 | 2.67e+3 / 1.70e+3 / 2.45e+2 / 1.68e+4 / 1.68e+4 / 8.63e+2 / 8.89e+2 / 2.17e+2 / 1.07e+3 |
| alpine | se | 0.105 | 7.93e+2 / 1.08e+3 / 7.49e+2 / 4.89e+3 / 5.14e+3 / 6.74e+2 / 6.39e+2 / 8.26e+2 / 6.50e+2 |
| hills | centre | 0.016 | 1.73e+1 / 2.18e+1 / 1.59e+1 / 3.77e+1 / 3.77e+1 / 9.64e+0 / 1.15e+1 / 1.59e+1 / 1.15e+1 |
| hills | nw | 0.016 | 5.19e+1 / 4.96e+1 / 2.88e+1 / 1.36e+2 / 1.36e+2 / 3.21e+1 / 3.31e+1 / 2.88e+1 / 3.31e+1 |
| hills | ne | 0.076 | 4.96e+2 / 1.17e+2 / 1.98e+1 / 6.08e+3 / 6.08e+3 / 9.08e+1 / 1.50e+2 / 2.07e+1 / 1.52e+2 |
| hills | sw | 0.023 | 5.01e+1 / 2.91e+1 / 2.38e+1 / 4.59e+2 / 4.59e+2 / 2.32e+1 / 2.19e+1 / 2.38e+1 / 2.19e+1 |
| hills | se | 0.148 | 2.63e+3 / 2.46e+3 / 2.11e+3 / 2.54e+3 / 2.54e+3 / 2.28e+3 / 2.36e+3 / 2.11e+3 / 2.37e+3 |
| piedmont | centre | 0.120 | 7.06e+2 / 8.51e+2 / 2.26e+1 / 4.33e+3 / 4.33e+3 / 2.17e+2 / 1.74e+2 / 1.78e+1 / 1.71e+2 |
| piedmont | nw | 0.194 | 3.22e+3 / 2.35e+3 / 5.30e+1 / 1.65e+4 / 1.65e+4 / 4.77e+2 / 8.85e+2 / 8.47e+1 / 8.45e+2 |
| piedmont | ne | 0.191 | 6.07e+3 / 3.19e+3 / 7.65e+2 / 1.98e+4 / 1.98e+4 / 2.27e+3 / 2.52e+3 / 8.05e+2 / 2.41e+3 |
| piedmont | sw | 0.374 | 4.47e+3 / 2.31e+3 / 8.01e+2 / 9.51e+4 / 9.52e+4 / 1.18e+3 / 1.56e+3 / 9.27e+2 / 1.51e+3 |
| piedmont | se | 0.072 | 6.04e+2 / 2.63e+2 / 8.42e+1 / 3.28e+3 / 3.28e+3 / 3.23e+2 / 2.77e+2 / 8.58e+1 / 2.79e+2 |
| coast | ne | 0.023 | 3.30e+1 / 2.26e+1 / 1.63e+1 / 3.63e+2 / 3.63e+2 / 2.43e+1 / 2.38e+1 / 1.63e+1 / 2.38e+1 |
| coast | se | 0.009 | 1.04e+1 / 8.88e+0 / 5.49e+0 / 1.25e+1 / 1.25e+1 / 7.43e+0 / 7.69e+0 / 5.49e+0 / 7.69e+0 |

## Reading
- Main shows the lattice: the 102 m peak stands 14 to 80 times over its neighbourhood at the median (alpine 39, hills 14, piedmont 80, coast 19), up to 360 on steep ground (hills' south-east window).
- E3p (4-cell kernel + creases) removes most of it: the median ratio falls to 7, 6, 12 and 10; E1 (edge-directed read + warp) lowers it a third on average (27, 13, 70, 13) and removes it where the ground is gentle but not on the steepest window.
- **E2 (the learned read) raises it**: alpine 39 to 54, hills 14 to 60, coast 19 to 116, piedmont unchanged (80 to 73). The peak's own power rises (hills north-east window 496 to 6,077) and so does the background (6 to 33): the filters, fitted to put back the relief a 102 m grid lacks, amplify the high-frequency structure of the stored `L`, the lattice's included. They are a sharpener of K7's steps, the thing the owner's degradation rule (2026-12-02) was written to avoid; training through K7's own carve (round 2) did not change that. E2c reads as E2 (the creases act only above a slope of 0.10; the windows are gentle).
- Round 2 of E1 and E3 (explorer's rows): E1 round 2 lowers the peak well (13, 9, 15, 14: alpine -66 %, hills -37 %, piedmont -82 %, coast -25 % from main), E3 round 2 less than round 1's E3p (16, 9, 52, 14 against 7, 5.5, 11.5, 10): the kernel mix 0.5 keeps more of the lattice; piedmont's 52 is the exception.
- The flown sets with the fast steering ('STEER_L=2', 'spike/o3-upscale' 685a6d5fb; main re-read on this build: the same numbers): E3p + STEER_L=2 reads 7.0 / 5.5 / 9.4 / 9.9 (round-1 E3p 7.3 / 5.5 / 11.5 / 9.9), E3 round 2 + STEER_L=2 18.7 / 8.9 / 52.4 / 14.0 (E3 round 2 with STEER_L=1: 16.2 / 8.9 / 52.1 / 14.0): the faster steering moves the 102 m peak by a few percent only; piedmont stays 52 with the E3 round 2 set and 9 with the E3p set (the kernel mix 0.5 is what keeps the lattice there).
- So on this reading E2 does not remove the 102 m steps; it makes them stronger, which agrees with the small held-out gain (the filters learn little that is predictable from a 102 m `L`) and a median change from main of about a metre. The owner's look decides, but the spectrum says E2 will look more stepped, not less.
- Limits: five windows a region (two on the coast), a 3.3 km window, a ratio against the median of a ring of bins (no calibration, as ordered), the peak at bins 32 and 64 only (a step along a diagonal puts its energy at (32, 32)), rivers off.
