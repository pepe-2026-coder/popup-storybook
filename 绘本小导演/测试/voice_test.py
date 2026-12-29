"""No changes to user profiles, drafts, or shelf."""
import sys,tempfile,copy,json
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'绘本制作器'))
import mcp,compose,playback
from compose import voices as v,c
with tempfile.TemporaryDirectory() as tmp:
    v.STORE=Path(tmp)/'voices'
    v.CONF=v.STORE/'profiles.json'
    c.PROJECTS=Path(tmp)/'projects'
    c.PROJECTS.mkdir()
    def act(name,**args):
        return mcp.operate('pbook_'+name,args)
    def operation(action,**data):
        return act('edit',action='voices',args=dict(action=action,**data))
    assert operation('list')['default']=='vivian'
    job=dict(project='测试工程',title='示例',scenes=[dict(id='s1',text='温柔的夜晚。',actors=['idle'])])
    a=act('create',**job)
    assert a['voice']=='vivian'
    def draft():return c.load(c.PROJECTS/'测试工程/draft.json')
    def key():return compose.recorded(draft(),job['scenes'][0])
    original=key()
    assert original==compose.recorded(dict(id='测试工程'),job['scenes'][0])
    operation('default',id='uncle_fu')
    assert key()==original
    second=act('create',**dict(job,project='另一工程'))
    assert second['voice']=='uncle_fu'
    act('settings',project='测试工程',voice='Uncle_Fu')
    assert key()!=original
    male=key()
    operation('rename',id='uncle_fu',name='低声讲述')
    assert key()==male
    assert v.profile(draft())['voice']=='uncle_fu'
    new=operation('add',id='uncle_fu',name='纪录片',style='用自然的普通话，清楚沉稳地讲。')['changed']
    act('settings',project='测试工程',voice=new)
    assert key() not in (male,original)
    custom=key()
    operation('remove',id=new)
    assert key()==custom
    assert len(playback.voice_drafts())==2
    act('settings',project='测试工程',voice='Vivian')
    assert key()==original
    assert v.display(draft())=='Vivian'
    try:operation('remove',id='vivian')
    except ValueError:pass
    else:assert False
    assert len([x for x in mcp.tools if x['name']=='pbook_voices'])==1
    print('PASS draft snapshots, default, cache separation, preset rename and removal, MCP voices')
