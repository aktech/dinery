#!/usr/bin/env python3
# Run inside a dine sandbox holding the claude credential: shows that msb
# swaps the token in only while its DNS answer for api.anthropic.com is
# within its TTL (see docs/notes/cred-401-evidence-needed.md).
import socket,struct,random,subprocess,time,os
def a(name,server='172.16.0.57'):
    tid=random.randint(0,65535)
    pkt=struct.pack('>HHHHHH',tid,0x0100,1,0,0,0)+b''.join(bytes([len(p)])+p.encode() for p in name.split('.'))+b'\0'+struct.pack('>HH',1,1)
    s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.settimeout(5);s.sendto(pkt,(server,53));d,_=s.recvfrom(2048)
    an=struct.unpack('>H',d[6:8])[0]; i=12
    while d[i]: i+=d[i]+1
    i+=5
    for _ in range(an):
        if d[i]&0xc0==0xc0: i+=2
        else:
            while d[i]: i+=d[i]+1
            i+=1
        t,c,ttl,l=struct.unpack('>HHIH',d[i:i+10]); i+=10
        if t==1: return '.'.join(map(str,d[i:i+l])),ttl
        i+=l
tok="sk-ant-oat01-"+os.environ["REST_OF_CLAUDE_CODE_OAUTH_TOKEN"]
def call(ip):
    out=subprocess.run(["curl","-s","-m","20","--resolve",f"api.anthropic.com:443:{ip}","-o","/dev/null","-w","%{http_code}","https://api.anthropic.com/v1/models","-H",f"Authorization: Bearer {tok}","-H","anthropic-version: 2023-06-01","-H","anthropic-beta: oauth-2025-04-20"],capture_output=True,text=True)
    return out.stdout
ip,ttl=a('api.anthropic.com')
print("resolved",ip,"ttl",ttl,"now ->",call(ip))
time.sleep(ttl+3)
print("after ttl, no new lookup ->",call(ip))
ip2,ttl2=a('api.anthropic.com')
print("re-resolved",ip2,"ttl",ttl2,"->",call(ip2))
