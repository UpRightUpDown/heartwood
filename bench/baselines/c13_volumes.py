# Independent check of the C13 volumes: the height fields are exact functions of
# x and y, because the control points sit at the Greville abscissas.
import numpy as np
M=(1<<64)-1
def rng(seed):
    s=seed
    while True:
        s=(s+0x9E3779B97F4A7C15)&M
        z=s; z=((z^(z>>30))*0xBF58476D1CE4E5B9)&M; z=((z^(z>>27))*0x94D049BB133111EB)&M
        yield ((z^(z>>31))>>11)*2.0**-53
def heights(seed):
    g=rng(seed); return np.array([[10+6*(next(g)-0.5) for j in range(8)] for i in range(8)])
U=np.array([0,0,0,0,8,16,24,32,40,40,40,40.])
def basis(x):
    x=np.asarray(x,float); n=len(U)-1
    N=[((x>=U[i])&(x<U[i+1])).astype(float) for i in range(n)]
    for p in range(1,4):
        N=[(np.where(U[i+p]>U[i],(x-U[i])/max(U[i+p]-U[i],1e-300)*N[i],0)+np.where(U[i+p+1]>U[i+1],(U[i+p+1]-x)/max(U[i+p+1]-U[i+1],1e-300)*N[i+1],0)) for i in range(n-p)]
    return np.array(N)
def field(H,x,y): return np.einsum('ij,ik,jk->k',H,basis(x),basis(y))
H1,H2=heights(1),heights(2)
gx,gw=np.polynomial.legendre.leggauss(8)
def cuts(lo,hi,ks): return sorted({lo,hi,*[k for k in ks if lo<k<hi]})
def grid1(c,n=1):
    X=[];W=[]
    for a,b in zip(c[:-1],c[1:]):
        for s in range(n):
            p=a+(b-a)*s/n;q=a+(b-a)*(s+1)/n
            X+=list(0.5*(p+q)+0.5*(q-p)*gx);W+=list(0.5*(q-p)*gw)
    return np.array(X),np.array(W)
k=[0,8,16,24,32,40]
x,wx=grid1(cuts(10,30,k)); X,Y=np.meshgrid(x,x); W=np.outer(wx,wx)
print('slab in box', repr((W*(field(H1,X.ravel(),Y.ravel()).reshape(X.shape)-5)).sum()))
# overlap: top of 1 (z<h1) and above bottom of 2 (z>h2+2) with x in 15..40, y in 12..40; positive part of h1-h2-2
def g(x,y): return field(H1,x,y)-(field(H2,x-15,y-12)+2)
def overlap(n):
    kx=k+[a+15 for a in k]; ky=k+[a+12 for a in k]
    ys,wy=grid1(cuts(12,40,ky),n)
    # in x: split each span at the roots of a cubic, exactly
    tot=0
    for yy,w in zip(ys,wy):
        c=cuts(15,40,kx)
        for a,b in zip(c[:-1],c[1:]):
            t=np.linspace(-1,1,4); xs=0.5*(a+b)+0.5*(b-a)*t*(1-1e-13)
            co=np.polyfit(t,g(xs,np.full(4,yy)),3)
            r=[z.real for z in np.roots(co) if abs(z.imag)<1e-12 and -1<z.real<1]
            e=[-1]+sorted(r)+[1]; P=np.polyint(co)
            for p,q in zip(e[:-1],e[1:]):
                if np.polyval(co,0.5*(p+q))>0: tot+=w*0.5*(b-a)*(np.polyval(P,q)-np.polyval(P,p))
    return tot
for n in (4,16): print("overlap of the slabs", repr(overlap(n)))
