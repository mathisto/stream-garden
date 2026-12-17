"""Hemoglobin's spectrum folded into linear sRGB channels, for the blood in the water.

Prints the 31-band table (400 to 700 nm, every 10 nm) that `src/blood.rs` (BANDS) and the water
shaders (BLOOD_BANDS) hold: whole blood's base-10 absorbance per cm per unit volume fraction
(oxyhemoglobin's molar extinction from OMLC, https://omlc.org/spectra/hemoglobin/summary.html,
times 150 g/L of hemoglobin over 64,500 g/mol), and each band's share of red, green and blue under
D65 daylight (CIE 1931 2-degree matching functions through the XYZ to linear sRGB matrix, negative
lobes clipped, each channel normalized to sum to 1). Also prints the transmittance of a few
fraction and path pairs and the Kubelka-Munk reflectance of deep bloody water, as checks.

Run: python -P tools/blood_bands.py
"""
import math
nm=list(range(400,701,10))
eps=[266232,466840,480360,246072,102580,62816,44480,33209.2,26629.2,23684.4,20932.8,20035.2,24202.4,39956.8,53236,43016,32613.2,44496,50104,14400.8,3200,1506,942,610,442,368,319.6,294,277.6,276,290]
cmf=[(0.01431,0.000396,0.06785),(0.04351,0.00121,0.2074),(0.13438,0.004,0.6456),(0.2839,0.0116,1.3856),(0.34828,0.023,1.74706),(0.3362,0.038,1.77211),(0.2908,0.06,1.6692),(0.19536,0.09098,1.28764),(0.09564,0.13902,0.81295),(0.03201,0.20802,0.46518),(0.0049,0.323,0.272),(0.0093,0.503,0.1582),(0.06327,0.71,0.07825),(0.1655,0.862,0.04216),(0.2904,0.954,0.0203),(0.43345,0.99495,0.00875),(0.5945,0.995,0.0039),(0.7621,0.952,0.0021),(0.9163,0.87,0.00165),(1.0263,0.757,0.0011),(1.0622,0.631,0.0008),(1.0026,0.503,0.00034),(0.85445,0.381,0.00019),(0.6424,0.265,0.00005),(0.4479,0.175,0.00002),(0.2835,0.107,0),(0.1649,0.061,0),(0.0874,0.032,0),(0.04677,0.017,0),(0.0227,0.00821,0),(0.011359,0.004102,0)]
d65=[82.75,91.49,93.43,86.68,104.86,117.01,117.81,114.86,115.92,108.81,109.35,107.80,104.79,107.69,104.41,104.05,100.0,96.33,95.79,88.69,90.01,89.60,87.70,83.29,83.70,80.03,80.21,82.28,78.28,69.72,71.61]
M=[(3.2406,-1.5372,-0.4986),(-0.9689,1.8758,0.0415),(0.0557,-0.2040,1.0570)]
W=[]
for (x,y,z),s in zip(cmf,d65):
    W.append([max(0.0,(m[0]*x+m[1]*y+m[2]*z)*s) for m in M])
tot=[sum(w[c] for w in W) for c in range(3)]
W=[[w[c]/tot[c] for c in range(3)] for w in W]
A=[e*150/64500 for e in eps]  # base-10 absorbance per cm per unit fraction
LN10=math.log(10)
SCAT=24.0
def T(c,Lcm): return [sum(w[ch]*math.exp(-LN10*a*c*Lcm) for w,a in zip(W,A)) for ch in range(3)]
def Rinf(): 
    out=[0,0,0]
    for w,a in zip(W,A):
        K=2*LN10*a; S=0.75*SCAT; q=K/S
        r=1+q-math.sqrt(q*q+2*q)
        for ch in range(3): out[ch]+=w[ch]*r
    return out
def srgb(v): return [round(255*(12.92*x if x<=0.0031308 else 1.055*x**(1/2.4)-0.055)) for x in v]
for c,L in [(1e-5,10),(1e-4,10),(1e-3,10),(3e-4,40),(2e-3,10),(2e-3,40),(2e-3,100)]:
    t=T(c,L); print(c,L,[round(x,3) for x in t], srgb(t))
print("Rinf",[round(x,3) for x in Rinf()], srgb(Rinf()))
print("// nm, a (base-10 absorbance per cm per unit blood fraction), w_r, w_g, w_b")
for n,a,w in zip(nm,A,W):
    print(f"    vec4({a:.4f}, {w[0]:.5f}, {w[1]:.5f}, {w[2]:.5f}), // {n} nm")
print([round(t,6) for t in [sum(w[c] for w in W) for c in range(3)]])

SC_FWD=0.75*SCAT
def band_consts(a):
    """Extinction per (fraction cm), then the Kubelka-Munk constants: y's rate, a + b, a - b."""
    k=LN10*a+SCAT
    ks=2*LN10*a/SC_FWD
    aa=1+ks; b=math.sqrt(ks*(ks+2))
    return k,2*b*SC_FWD,aa+b,aa-b
def optics(table,x):
    t=[0,0,0]; r=[0,0,0]
    for a,w in table:
        k,beta,apb,amb=band_consts(a)
        y=math.exp(-beta*x)
        tr=math.exp(-k*x); rr=(1-y)/(apb-amb*y)
        for ch in range(3): t[ch]+=w[ch]*tr; r[ch]+=w[ch]*rr
    return t,r
def groups(n):
    order=sorted(range(len(A)),key=lambda i:A[i])
    le=[math.log(A[i]) for i in order]; m=len(le)
    from functools import lru_cache
    @lru_cache(None)
    def split(i,g):
        if g==1: return (le[m-1]-le[i],(m,))
        best=None
        for j in range(i+1,m-g+2):
            sp,cuts=split(j,g-1)
            v=max(le[j-1]-le[i],sp)
            if best is None or v<best[0]: best=(v,(j,)+cuts)
        return best
    out=[]; start=0
    for cut in split(0,n)[1]:
        idx=order[start:cut]; start=cut
        w=[sum(W[i][ch] for i in idx) for ch in range(3)]
        wt=[sum(W[i]) for i in idx]
        a=math.exp(sum(math.log(A[i])*q for i,q in zip(idx,wt))/sum(wt))
        out.append((a,w))
    return out
G=groups(8)
full=list(zip(A,W))
err_t=err_r=0.0
for e in range(-50,26):
    x=10**(e/10)
    t1,r1=optics(full,x); t2,r2=optics(G,x)
    err_t=max(err_t,max(abs(p-q) for p,q in zip(t1,t2))); err_r=max(err_r,max(abs(p-q) for p,q in zip(r1,r2)))
print(f"// 8 merged bands: largest error against 31 bands, transmittance {err_t:.4f}, reflectance {err_r:.4f}")
for a,w in G:
    k,beta,apb,amb=band_consts(a)
    print(f"    blood_band(&o, vec4({k:.5g}, {beta:.5g}, {apb:.6g}, {amb:.6g}), vec3({w[0]:.5f}, {w[1]:.5f}, {w[2]:.5f}), c, path, short, layer); // a {a:.4g}")
