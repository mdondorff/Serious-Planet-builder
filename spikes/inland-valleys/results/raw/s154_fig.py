import numpy as np, matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
N=3072; S=4
f=lambda p: np.fromfile(p,dtype='<f4').reshape(N,N).astype(np.float64)
B=f('alpine-s0/base.f32'); A=f('alpine-s0/s0.f32'); land=B>0
fig,ax=plt.subplots(1,2,figsize=(17,8),gridspec_kw={'width_ratios':[1.1,1]})
a=ax[0]
ls=matplotlib.colors.LightSource(azdeg=315,altdeg=40)
bs=B[::S,::S]; a.imshow(ls.hillshade(bs,vert_exag=0.05,dx=S*101.8,dy=S*101.8),cmap='gray',extent=[0,N*0.1018,N*0.1018,0])
def over(mask,color,label):
    m=mask[::S,::S]; ys,xs=np.nonzero(m); a.scatter(xs*S*0.1018,ys*S*0.1018,s=0.6,c=color,label=label,linewidths=0)
over(land&(A<=0.25)&(A>=-0.25),'#00bcd4','K5 surface at the floor (|s0| <= 0.25 m): %d cells'%(land&(A<=0.25)&(A>=-0.25)).sum())
over(land&(A<-0.25),'#e53935','K5 surface below the sea (s0 < -0.25 m): %d cells'%(land&(A<-0.25)).sum())
over(B<=0,'#ffeb3b','base at or under 0 m (inland ocean pockets, the sea)')
a.set_title('Alpine region (313 km): where K5 grades the valleys to the sea level (S7 main bench, drivers off)'); a.set_xlabel('km'); a.set_ylabel('km'); a.legend(loc='lower right',markerscale=12,fontsize=8)
b=ax[1]
names=['main\n(taper 60 m)','taper 20 m','taper 0\n(full uplift)','inland ocean\npockets not outlets']
fl=[63826,43703,15635,90859]; ov=[25046,19886,14273,41781]
x=np.arange(4); b.bar(x-0.2,fl,0.4,color='#00bcd4',label='land cells with s0 <= 0.25 m'); b.bar(x+0.2,ov,0.4,color='#e53935',label='land cells with s0 < -0.25 m')
for i in range(4): b.text(x[i]-0.2,fl[i]+800,str(fl[i]),ha='center',fontsize=8); b.text(x[i]+0.2,ov[i]+800,str(ov[i]),ha='center',fontsize=8)
b.set_xticks(x); b.set_xticklabels(names); b.set_ylabel('cells (101.8 m)'); b.legend(); b.set_title('K5 surface of the alpine region under four K5 variants (scratch switches)')
plt.tight_layout(); plt.savefig('s154_fig.jpg',dpi=80,pil_kwargs={'quality':85}); print('ok')
