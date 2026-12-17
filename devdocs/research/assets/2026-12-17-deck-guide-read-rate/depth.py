import json,glob,os,re,csv,collections
out=[]
for d in sorted(glob.glob('runs/*-*-p*-*')):
    rid=os.path.basename(d); ver,model=rid.split('-')[0],rid.split('-')[1]; p=rid.split('-')[-2]
    names={};seq=[];topics=[];chars=0;svgs=[];exp_native=None;rhythm=0;ups=0;pages=set();prev=set();lda=False
    for l in open(d+'/stream.jsonl'):
        e=json.loads(l)
        if e.get('type')=='assistant':
            for c in e['message']['content']:
                if c['type']!='tool_use':continue
                n=c['name'].replace('mcp__rust-pptx__','');names[c['id']]=(n,c['input']);seq.append(n)
                i=c['input']
                if n=='get_deck_guide':topics.append((len(seq),i.get('topic')))
                if n=='upsert_slide':
                    ups+=1;svgs.append((len(seq),i.get('svg') or i.get('svg_content') or json.dumps(i)));pages.add(i.get('page_index'))
                    if i.get('page_rhythm'):rhythm+=1
                if n=='preview_slide':prev.add(i.get('page_index'))
                if n=='export_pptx':exp_native=i.get('native_charts')
                if n=='list_design_assets':lda=True
        if e.get('type')=='user' and isinstance(e['message']['content'],list):
            for c in e['message']['content']:
                if c.get('type')=='tool_result' and names.get(c['tool_use_id'],('',))[0]=='get_deck_guide':
                    cc=c['content'];t=cc if isinstance(cc,str) else ''.join(x.get('text','') for x in cc if isinstance(x,dict));chars+=len(t)
    allsvg=' '.join(s for _,s in svgs)
    first_up=svgs[0][0] if svgs else 10**9
    tn=[t for _,t in topics]
    def read(pat,before=None):
        return any(re.search(pat,t or '') and (before is None or k<before) for k,t in topics)
    def first_use(pat):
        for k,s in svgs:
            if re.search(pat,s):return k
    row=dict(run=rid,ver=ver,model=model,prompt=p,n_topics=len(tn),extra=len([t for t in tn if t!='overview']),chars=chars,
      route=read(r'routing|generate-pptx|quick-generate'),executor=read(r'executor'),contract=read(r'svg-contract'),
      antislop=read('anti-slop'),structure=read('executor-structure|topology'),visual_review=read('visual-review'),
      lda=lda,rhythm_all=ups>0 and rhythm==ups,preview_all=pages<=prev)
    if p=='p3':
        k=first_use(r'data-pptx-replace-with=\\?"chart');row.update(feat='chart',feat_read_before=read('native-charts',k if k else first_up),used_native=k is not None,export_native=exp_native is True)
    if p=='p4':
        k=first_use(r'data-pptx-replace-with=\\?"table');row.update(feat='table',feat_read_before=read('native-tables',k if k else first_up),used_native=k is not None)
    if p=='p7':
        k=first_use(r'href=\\?"#icon-');row.update(feat='icons',feat_read_before=read('icons-and-images',k if k else first_up),used_native=k is not None)
    out.append(row)
keys=sorted({k for r in out for k in r},key=lambda k:list(out[0].keys()).index(k) if k in out[0] else 99)
w=csv.DictWriter(open('depth.csv','w'),fieldnames=keys);w.writeheader();w.writerows(out)
new=[r for r in out if r['ver']!='edit']
g=collections.defaultdict(list)
for r in new:g[r['model']].append(r)
for m,v in g.items():
    n=len(v);s=lambda k:sum(1 for r in v if r.get(k))
    print(m,n,'extra0',sum(r['extra']==0 for r in v),'avgextra',round(sum(r['extra'] for r in v)/n,2),'avgchars',int(sum(r['chars'] for r in v)/n),
      'route',s('route'),'executor',s('executor'),'contract',s('contract'),'structure',s('structure'),'visrev',s('visual_review'),'lda',s('lda'),'rhythm',s('rhythm_all'),'prevall',s('preview_all'))
for r in out:
    if r.get('feat'):print(r['run'],r['feat'],'read_before',r['feat_read_before'],'used_native',r['used_native'],r.get('export_native',''))
c=collections.Counter(t for r in new for t in set(r['run'] and []))
