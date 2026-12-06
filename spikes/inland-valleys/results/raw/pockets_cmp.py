"""SPIKE-154: K5's surface s0 of the alpine region with the base's inland ocean pockets as outlets (main) against without (PLANET_SPIKE_POCKETS=1), drivers off, the same B."""
import numpy as np
N=3072
f=lambda p: np.fromfile(p,dtype='<f4').reshape(N,N).astype(np.float64)
B=f('alpine-s0/base.f32'); A=f('alpine-s0/s0.f32'); P=f('alpine-pockets/s0.f32')
print('B equal:',np.abs(B-f('alpine-pockets/base.f32')).max())
land=B>0; d=P-A
ch=np.abs(d)>0.01
print(f'cells whose s0 differs by more than 0.01 m: {ch.sum()} ({100*ch.sum()/N/N:.2f} % of the region); land {int((ch&land).sum())}; raised {int((d>0.01).sum())}, lowered {int((d<-0.01).sum())}; |d| p50/p90/p99/max over the changed cells {np.percentile(np.abs(d[ch]),[50,90,99]).round(2)} {np.abs(d).max():.1f} m')
for nm,s in [('main outlets',A),('pockets not outlets',P)]:
    print(f'{nm}: land cells s0 <= 0.25: {(land&(s<=0.25)).sum()}; s0 < -0.25: {(land&(s<-0.25)).sum()}; s0 < 50: {(land&(s<50)).sum()}; s0 < 5: {(land&(s<5)).sum()}; min {s[land].min():.1f}')
vf=land&(A<50)
print(f'valley floors of main (s0 < 50, {vf.sum()} cells): raised by more than 1 m on {(vf&(d>1)).sum()} ({100*(vf&(d>1)).sum()/vf.sum():.1f} %), mean change {d[vf].mean():.2f} m; at the floor (A <= 0.25, {(land&(A<=0.25)).sum()} cells): mean rise {d[land&(A<=0.25)].mean():.2f} m, raised > 1 m on {(land&(A<=0.25)&(d>1)).sum()}')
# the largest changes: where, how big
big=np.abs(d)>20
print('cells changed by more than 20 m:',big.sum(),' raised',int((d>20).sum()),' lowered',int((d<-20).sum()))
