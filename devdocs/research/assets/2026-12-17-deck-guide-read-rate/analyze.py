import json,glob,os,re,csv,sys
rows=[]
FEAT={'p3':'native-charts','p4':'native-tables','p7':'icons'}
for d in sorted(glob.glob('runs/*-*-p*-*')):
    rid=os.path.basename(d); f=d+'/stream.jsonl'
    if not os.path.exists(d+'/exit.txt'): continue
    ver,model,p,rep=rid.split('-')[0],rid.split('-')[1],rid.split('-')[-2],rid.split('-')[-1]
    last={};nwarn=0;kinds=set();seq=[];names={};warn_first=None;topics=[];first_upsert=None;first_guide=None;anti_after=None
    res={};non_mcp=[];denials=[];exported=False;cost=None;turns=None;err=None
    for l in open(f):
        try:e=json.loads(l)
        except: continue
        t=e.get('type')
        if t=='assistant':
            for c in e['message']['content']:
                if c['type']!='tool_use': continue
                n=c['name'].replace('mcp__rust-pptx__','');names[c['id']]=n;i=len(seq);seq.append(n)
                if n=='get_deck_guide':
                    tp=c['input'].get('topic');topics.append(tp)
                    if first_guide is None: first_guide=i
                    if tp=='anti-slop' and warn_first is not None and anti_after is None: anti_after=i
                if n=='upsert_slide' and first_upsert is None: first_upsert=i
                if n=='export_pptx': exported=True
                if not c['name'].startswith('mcp__') and n not in('ToolSearch',): non_mcp.append(n)
        if t=='user':
            cont=e.get('message',{}).get('content')
            if isinstance(cont,list):
                for c in cont:
                    if c.get('type')=='tool_result' and names.get(c['tool_use_id'])=='upsert_slide':
                        cc=c.get('content'); txt=cc if isinstance(cc,str) else ''.join(x.get('text','') for x in cc if isinstance(x,dict))
                        try: ws=json.loads(txt).get('validation_warnings') or []
                        except Exception: ws=[]
                        try: pg=json.loads(txt).get('page_index')
                        except Exception: pg=None
                        last[pg]=len(ws)
                        if ws:
                            nwarn+=1
                            for w_ in ws: kinds.add(w_.split(']')[0].strip('['))
                            if warn_first is None: warn_first=len(seq)-1
        if t=='result':
            cost=e.get('total_cost_usd');turns=e.get('num_turns');denials=[x.get('tool_name') for x in e.get('permission_denials',[])];err=e.get('subtype')
    guide_before=first_guide is not None and (first_upsert is None or first_guide<first_upsert)
    feat=FEAT.get(p)
    feat_read=None
    if feat: feat_read=any(feat in (tp or '') for tp in topics)
    rows.append(dict(run=rid,ver=ver,model=model,prompt=p,rep=rep,guide_any=first_guide is not None,guide_before_upsert=guide_before,
      overview='overview' in topics or any('SKILL' in (x or '') for x in topics),topics='|'.join(map(str,topics)),
      warned=warn_first is not None,warn_results=nwarn,final_pages_warned=sum(1 for v in last.values() if v),pages=len(last),warn_kinds='|'.join(sorted(kinds)),anti_slop_any='anti-slop' in topics,anti_slop_after_warn=(anti_after is not None) if warn_first is not None else None,
      feat_guide_read=feat_read,upserts=seq.count('upsert_slide'),previews=seq.count('preview_slide'),exported=exported,
      non_mcp='|'.join(non_mcp),denials='|'.join(map(str,denials)),cost=cost,turns=turns,result=err))
w=csv.DictWriter(open('results.csv','w'),fieldnames=list(rows[0].keys()));w.writeheader();w.writerows(rows)
for r in rows: print(r['run'],r['guide_any'],r['guide_before_upsert'],r['topics'],'warn',r['warned'],r['warn_results'],'anti',r['anti_slop_any'],r['anti_slop_after_warn'],'feat',r['feat_guide_read'],'exp',r['exported'],r['non_mcp'],r['denials'],r['cost'])
