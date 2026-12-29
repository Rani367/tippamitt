import numpy as np,struct,sys
p='/Users/rani/code/rust/localSkydive/.bench/models/gradium/phonon-31m-en/default-voice.safetensors'
b=open(p,'rb').read();n=struct.unpack('<Q',b[:8])[0];h=b[8:8+n];v=np.frombuffer(b[8+n:],'<f4').reshape(512,125)
r=np.random.default_rng(2);m=v.mean(1,keepdims=True);d=v-m
U,S,Vt=np.linalg.svd(d,full_matrices=False)
for i in range(int(sys.argv[1])):
    a=r.uniform(.2,1.2);k=U[:,:40]@(r.normal(size=(40,1))*S[:40,None]/np.sqrt(125))*a
    w=r.normal(size=(512,1))*m.std()*r.uniform(0,.8)
    g=np.exp(r.normal(size=(512,1))*r.uniform(0,.35))
    x=(m+k+w)+d*g*r.uniform(.7,1.2)
    open(f'voices3/v{i:03d}.safetensors','wb').write(b[:8]+h+x.astype('<f4').tobytes())
