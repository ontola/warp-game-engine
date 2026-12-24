"""terrain_fly: frames 120..599 of the flight."""
import json; from collections import defaultdict; import summary as S
for n in ('trees','no-trees'):
    b=f'B-terrain-fly-{n}-1440.json'; g=[x for x in json.load(open(b+'.gpu.json')) if x['frame']>=120]; c=[x for x in json.load(open(b+'.cpu.json')) if x['frame']>=120]; t=json.load(open(b))[115:]
    un=[S.union([(a[1],a[2]) for a in x['spans']]) for x in g]; N=len(g); per=defaultdict(float); cnt=defaultdict(int)
    for x in g:
        for k,m in x['passes']: per[k]+=m
        for a in x['spans']: cnt[a[0]]+=1
    sp=lambda x,k: sum(m for s in ([x['renderer_spans'][0]] if x['renderer_spans'] else []) for a,m in s if a==k)
    p=lambda v:f'{S.pc(v,.5):.2f} / {S.pc(v,.95):.2f}'
    print(f'\n### B-terrain-fly-{n}-1440\n2560x1440, 1 view, {N} GPU samples; {S.clocks(b[:-5])}')
    print('GPU covered',p(un),'| encode',p([x['draw']['render_ms'] for x in c]),'| submit span',p([sp(x,'submit') for x in c]),'| game draw',p([x['draw']['game_ms'] for x in c]),'| terrain update',p([x['terrain_ms'] for x in c]),'| wall incl. readback',p(t),'| timed root passes',S.pc([len(x['spans']) for x in g],.5),'max',max(len(x['spans']) for x in g))
    print('top: '+'; '.join(f'{k} {m/N:.2f} (x{cnt[k]/N:.3g})' for k,m in sorted(per.items(),key=lambda x:-x[1])[:12]))
