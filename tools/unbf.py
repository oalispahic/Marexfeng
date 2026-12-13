"""Decrypt Baofeng UV-5RH/5RM .BF update files.
usage: unbf.py <out_dir> <file.BF> [...]
writes <name>.r1.bin (app, load @0x08001000) and <name>.r2.bin (@0x1FFFE400)
"""
import sys,struct,re,os
K1=b"KDHT";K2=b"RBGI"
def x(b,k):
    o=bytearray(b)
    for i,c in enumerate(o):
        kk=k[i%4]
        if c not in (0,0xff,kk,kk^0xff): o[i]^=kk
    return bytes(o)
def dec(d):
    n=-(-len(d)//1024);out=b""
    for i in range(n):
        p=d[i*1024:(i+1)*1024]
        if 2<=i<n-2:
            if i%3==1:p=x(p,K1)
            elif i%3==2:p=x(p,K2)
        out+=p
    return out
out=sys.argv[1]
for f in sys.argv[2:]:
    raw=open(f,'rb').read();c,l1,l2=struct.unpack_from(">BLL",raw,0)
    r1=dec(raw[16:16+l1]);r2=raw[16+l1:16+l1+l2]
    sp,rv=struct.unpack_from("<LL",r1,0)
    s=[m.decode() for m in re.findall(rb'[ -~]{5,}',r1) if re.search(rb'(?i)V\d|5RH|NRF|BK|ver|FD|68',m)]
    print(f.split('/')[-1],c,hex(l1),hex(l2),'SP',hex(sp),'RV',hex(rv),s[:12])
    open(os.path.join(out,os.path.basename(f)+'.r1.bin'),'wb').write(r1);open(os.path.join(out,os.path.basename(f)+'.r2.bin'),'wb').write(r2)
