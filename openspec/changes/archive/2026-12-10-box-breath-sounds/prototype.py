import numpy as np, scipy.signal as sg, scipy.io.wavfile as wf, sys
SR=44100
rng=np.random.default_rng(1)
def breath(secs, inhale, style):
    n=int(secs*SR); t=np.linspace(0,1,n)
    w=rng.standard_normal(n)
    if style=="air":   # airy breath: band-passed noise sweeping
        lo,hi=(400,1600) if inhale else (1400,350)
        fc=lo+(hi-lo)*t
    else:              # ocean: low, warmer
        lo,hi=(200,700) if inhale else (650,180)
        fc=lo+(hi-lo)*t
    # time-varying 2-pole bandpass, blockwise
    out=np.zeros(n); blk=512; zi=None
    for i in range(0,n,blk):
        f=fc[i]; b,a=sg.butter(2,[f*0.6/(SR/2),min(f*1.6,SR/2-1)/(SR/2)],'band')
        if zi is None or len(zi)!=max(len(a),len(b))-1: zi=sg.lfilter_zi(b,a)*0
        out[i:i+blk],zi=sg.lfilter(b,a,w[i:i+blk],zi=zi)
    if inhale: env=np.sin(np.pi/2*np.clip(t/0.85,0,1))**1.5*np.clip((1-t)/0.08,0,1)
    else:      env=np.clip(t/0.06,0,1)*(1-t)**1.3
    y=out*env; y/=np.abs(y).max(); y*=0.6
    return (y*32767).astype(np.int16)
for style in ("air","ocean"):
    for secs in (4,7):
        for inh,name in ((True,"ein"),(False,"aus")):
            wf.write(f"{style}-{name}-{secs}s.wav",SR,breath(secs,inh,style))
    # a whole 4-4-4-4 cycle preview with silence in holds
    sil=np.zeros(4*SR,np.int16)
    cyc=np.concatenate([breath(4,True,style),sil,breath(4,False,style),sil]*2)
    wf.write(f"{style}-zyklus-4444.wav",SR,cyc)
import numpy as np, scipy.signal as sg, scipy.io.wavfile as wf
SR=44100; rng=np.random.default_rng(7)
def tvfilter(x, band_of, blk=256):
    out=np.zeros_like(x); zi=None
    for i in range(0,len(x),blk):
        lo,hi=band_of(i/len(x))
        b,a=sg.butter(2,[lo/(SR/2),min(hi,SR/2-100)/(SR/2)],'band')
        if zi is None: zi=np.zeros(max(len(a),len(b))-1)
        out[i:i+blk],zi=sg.lfilter(b,a,x[i:i+blk],zi=zi)
    return out
def env(t,inhale):
    if inhale: return np.sin(np.pi/2*np.clip(t/0.85,0,1))**1.5*np.clip((1-t)/0.08,0,1)
    return np.clip(t/0.06,0,1)*(1-t)**1.3
def norm(y,lvl): y=y/np.abs(y).max()*lvl; return (y*32767).astype(np.int16)
def whisper(secs,inh):   # soft, high, wispy
    n=int(secs*SR); t=np.linspace(0,1,n); w=rng.standard_normal(n)
    y=tvfilter(w,lambda p:((2500+1500*p) if inh else (4000-1500*p), (7000+2000*p) if inh else (9000-2000*p)))
    e=env(t,inh)**1.4   # softer onset
    return norm(y*e,0.35)
def wind(secs,inh):      # broad, with slow gusts
    n=int(secs*SR); t=np.linspace(0,1,n); w=rng.standard_normal(n)
    y=tvfilter(w,lambda p:((300+900*p) if inh else (1200-900*p), (2500+2500*p) if inh else (5000-2500*p)))
    gust=1+0.25*np.interp(np.arange(n),np.linspace(0,n,12),rng.uniform(-1,1,12))
    return norm(y*env(t,inh)*gust,0.55)
def natural(secs,inh):   # vocal-tract formants, like breathing through the mouth
    n=int(secs*SR); t=np.linspace(0,1,n); w=rng.standard_normal(n)
    sh=1.0+0.15*(t if inh else 1-t)
    y=sum(g*tvfilter(w,lambda p,f=f:(f*0.85*(1+0.15*(p if inh else 1-p)),f*1.15*(1+0.15*(p if inh else 1-p)))) for f,g in ((600,1.0),(1300,0.7),(2600,0.4)))
    return norm(y*env(t,inh),0.55)
for name,f in (("hauch",whisper),("wind",wind),("natuerlich",natural)):
    for secs in (4,7):
        wf.write(f"{name}-ein-{secs}s.wav",SR,f(secs,True)); wf.write(f"{name}-aus-{secs}s.wav",SR,f(secs,False))
    sil=np.zeros(4*SR,np.int16)
    wf.write(f"{name}-zyklus-4444.wav",SR,np.concatenate([f(4,True),sil,f(4,False),sil]*2))
