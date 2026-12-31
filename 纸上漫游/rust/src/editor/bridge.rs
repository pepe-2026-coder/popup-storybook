use super::*;
use std::io::BufRead;
fn params(a: &V) -> Vec<String> {
    let mut v = vec![];
    for k in [
        "mode", "short", "fps", "encoder", "workers", "style", "kind", "limit", "scene", "at", "actor", "type", "view",
    ] {
        if let Some(x) = a.get(k) {
            v.extend([
                format!("--{k}"),
                x.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| x.to_string()),
            ]);
        }
    }
    if a["captions"] == false {
        v.push("--no-cc".into())
    }
    if yes(&a["mix"]) {
        v.push("--mix".into())
    }
    v
}
pub fn call(name: &str, a: &V) -> Result<V> {
    let project = txt(&a["project"]);
    let book = txt(&a["book"]);
    let scene = txt(&a["scene"]);
    let operation = txt(&a["action"]);
    let flags = params(a);
    let voice_workers=|name:&str|->Result<usize>{match a.get(name){None=>Ok(0),Some(v)=>Ok(usize::try_from(v.as_u64().context("录音并行数应为整数")?)?)}};
    match name.trim_start_matches("pbook_") {
        "projects" | "library" => projects(txt(&a["query"])),
        "vector" => vector::action(operation, a),
        "motion" => vault::motion(operation,a),
        "catalog" | "assets" if operation.is_empty() || operation == "search" => {
            let mut args = vec!["find".into(), txt(&a["query"]).into()];
            args.extend(flags);
            vault::find(&args)
        }
        "assets" => vault::asset(operation, a, &[]),
        "create" => {
            let mut data = a.clone();
            if arr(&data["scenes"]).is_empty() {
                data["scenes"] = json!([{"id":"_empty","text":"占位","silent":true}])
            }
            let mut b = compose::draft(data)?;
            let dir = path(txt(&b["id"]))?;
            ensure!(
                !dir.join("draft.json").exists() && !dir.join("timeline.json").exists(),
                "项目已存在"
            );
            if arr(&a["scenes"]).is_empty() {
                b["scenes"] = json!([])
            }
            history(&dir, &b)?;
            view(&b, "", "")
        }
        "read" | "see" => view(&load_project(project)?, scene, txt(&a["field"])),
        "scene" | "settings" => {
            let mut b = load_project(project)?;
            ensure!(b["master"].is_null(), "精调请用 tune");
            if name.ends_with("scene") {
                let q = &a["scene"];
                let k = label(txt(&q["id"]))?;
                let list = b["scenes"].as_array_mut().context("分镜")?;
                if let Some(s) = list.iter_mut().find(|s| s["id"] == k) {
                    *s = q.clone()
                } else {
                    list.push(q.clone())
                }
            } else {
                let fields = a.get("settings").unwrap_or(a);
                for k in [
                    "voice",
                    "music",
                    "mix",
                    "align",
                    "sky",
                    "frame",
                    "paper",
                    "ground",
                    "template",
                    "decor",
                    "motions",
                    "rigs",
                    "fadeOut",
                    "reviewRequired",
                ] {
                    if let Some(v) = fields.get(k) {
                        b[k] = v.clone();
                        if k == "voice" {
                            b["voiceProfile"] = voice::profile(txt(v))?;
                            b["voice"] = b["voiceProfile"]["id"].clone()
                        }
                    }
                }
            }
            compose::bind(&mut b)?;
            if !arr(&b["scenes"]).is_empty() {
                compose::compile(&b, true)?;
            }
            history(&path(project)?, &b)?;
            view(&b, "", "")
        }
        "prepare" => review::prepare(&story(a.get("item").unwrap_or(a), false)?),
        "accept" => review::accept(
            &story(a.get("item").unwrap_or(a), false)?,
            txt(&a["stamp"]),
            txt(&a["note"]),
        ),
        "narrate" => voice::record(&load_project(project)?,voice_workers("workers")?,txt(&a["device"])),
        "record" => voice::early(a.get("item").unwrap_or(a).clone(),voice_workers("workers")?,txt(&a["device"])),
        "status" => voice::status(&path(project)?,txt(&a["job"]),yes(&a["details"])),
        "listen" => listen::call(a.get("item").unwrap_or(a),a),
        "studio" => studio::call(a),
        "crew" => crew::report(a.get("item").unwrap_or(a),scene),
        "tune" => tune(project, a["changes"].clone()),
        "restore" => restore(book, project),
        "voices" => voice::manage(&[
            "voices".into(),
            operation.into(),
            txt(&a["id"]).into(),
            txt(&a["name"]).into(),
            txt(&a["base"]).into(),
            txt(&a["style"]).into(),
        ]),
        "proof" => {
            let mut args = vec!["proof".into()];
            args.extend(flags);
            movie::proof(&load_project(project)?, &args)
        }
        "preview" => {
            let mut args = vec![
                "preview".into(),
                project.into(),
                scene.into(),
                "--at".into(),
                math(a, "progress", 0.62).to_string(),
            ];
            if a["mode"] == "tall" {
                args.push("--tall".into())
            }
            movie::proof(&load_project(project)?, &args)
        }
        "rig" => {
            if operation == "bind" {
                return rig::bind(&a["parts"]);
            }
            if operation == "actions" {
                return Ok(rig::actions());
            }
            ensure!(
                matches!(operation, "check" | "pose" | "lab"),
                "骨骼操作支持 actions、bind、check、pose 或 lab"
            );
            path(project)?;
            ensure!(
                !project.ends_with(".json") && project != "-",
                "需要已有项目名"
            );
            let mut args = vec!["rig".into(), operation.into(), project.into(), scene.into()];
            args.extend(flags);
            bones::command(&args)
        }
        "publish" => build(&json!(project),voice_workers("voiceWorkers")?),
        "html" => html::export(lookup(book)?.to_str().context("书包路径")?),
        "export" => {
            lookup(book)?;
            movie::export(lookup(book)?.to_str().context("路径")?, &flags)
        }
        "play" => {
            let p = lookup(book)?;
            let mut cmd = Command::new(std::env::current_exe()?.with_file_name("pbook-player.exe"));
            cmd.arg(p);
            if a["mode"] == "tall" {
                cmd.arg("--tall");
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .stdin(std::process::Stdio::null())
                .spawn()?;
            Ok(json!({"opened":book}))
        }
        "batch" => {
            let mut results = vec![];
            let items = arr(&a["items"]);
            ensure!((1..=50).contains(&items.len()), "需要 items");
            for item in items {
                let mut row = if let Some(s) = item.as_str() {
                    lookup(s)?;
                    json!({"book":s})
                } else {
                    build(item,voice_workers("voiceWorkers")?)?
                };
                if a["mode"].is_string() && a["mode"] != "book" {
                    row["video"] =
                        movie::export(lookup(txt(&row["book"]))?.to_str().context("路径")?, &flags)?
                }
                results.push(row);
            }
            Ok(json!(results))
        }
        _ => bail!("未知操作 {name}"),
    }
}
fn schema() -> V {
    let mut tools = vec![];
    for (name,text,keys,required) in [
 ("assets","搜素材。type=vector/motion，view=ids/brief/full，默认最多 6 条摘要。action search/register/sheet/tag/preview/harvest","action query type view style kind limit id file title tags grid ids rect book","action"),
 ("vector","矢量画室。action example/list/read(name)/source(id,layer)/save(doc)/register(doc,id,kind)/boolean(op,paths)。路径按底层到顶层排列","action doc id name kind op paths layer query","action"),
 ("motion","独立动作。action example/list/read(id,joint)/register(version=1,id,tracks)","action query id version tracks tags joint limit","action"),
 ("batch","同步制作一批绘本，items 放短分镜对象或已发布书名。mode book/wide/tall/both，视频 encoder auto/nvenc/qsv/cpu/hevc，绘制 workers 0 至 16，录音 voiceWorkers 0 至 4","items mode short fps captions encoder workers voiceWorkers","items"),
 ("edit","项目操作。action projects/create/see/scene/settings/prepare/accept/record/status/studio/crew/listen/proof/tune/publish/restore/voices/export/html，html 用 book 导出横屏离线网页，args 传 project 或 item。record 可选 workers 和 device，status 可选 job 和 details，studio 用 op 立项、确认、调度、交接和查询，crew 可选 scene，listen 按 scene 取音频，逐幕实听后传 stamp、reviewer、rhythm、quality 和 decision=pass/reject，publish 可选 voiceWorkers","action args","action args"),
 ("preview","指定项目单幕抽帧，返回本地路径","project scene mode progress","project scene"),
 ("rig","骨骼。action actions/bind/check/pose/lab。lab 传 project 导出单文件交互审查页，bind 传 parts，pose 传 project、scene、actor 和 at","action parts project scene actor at","action"),
 ("play","用独立本机播放器打开书架中的绘本","book mode","book")]{
 let mut fields=json!({});for key in keys.split_whitespace(){let ty=match key{"items"|"grid"|"ids"|"rect"|"paths"=>"array","args"|"parts"|"doc"|"tracks"=>"object","version"|"limit"|"short"|"fps"|"actor"|"workers"|"voiceWorkers"=>"integer","progress"|"at"=>"number","captions"=>"boolean",_=>"string"};fields[key]=json!({"type":ty});}
 tools.push(json!({"name":format!("pbook_{name}"),"description":text,"inputSchema":{"type":"object","properties":fields,"required":required.split_whitespace().collect::<Vec<_>>()}}));
 }
    json!({"tools":tools})
}
pub fn serve() -> Result<()> {
    for row in std::io::stdin().lock().lines() {
        let Ok(req) = serde_json::from_str::<V>(&row?) else {
            continue;
        };
        if req.get("id").is_none() {
            continue;
        }
        let p = &req["params"];
        let mut resp = json!({"jsonrpc":"2.0","id":req["id"]});
        let result = match txt(&req["method"]) {
            "initialize" => {
                json!({"protocolVersion":p["protocolVersion"].as_str().unwrap_or("2025-06-18"),"serverInfo":{"name":"pbook","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
            }
            "ping" => json!({}),
            "tools/list" => schema(),
            "tools/call" => {
                let name = txt(&p["name"]);
                let a = &p["arguments"];
                let r = if name == "pbook_edit" {
                    call(txt(&a["action"]), &a["args"])
                } else {
                    call(name, a)
                };
                let (msg, err) = match r {
                    Ok(v) => (v.to_string(), false),
                    Err(e) => (format!("{e:#}"), true),
                };
                json!({"content":[{"type":"text","text":msg}],"isError":err})
            }
            _ => {
                resp["error"] = json!({"code":-32601,"message":"Method not found"});
                output(&resp);
                continue;
            }
        };
        resp["result"] = result;
        output(&resp);
        std::io::stdout().flush()?;
    }
    Ok(())
}
