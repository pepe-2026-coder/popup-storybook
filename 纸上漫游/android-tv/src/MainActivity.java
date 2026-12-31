package cn.paperwalk.tv;

import android.app.*;
import android.content.*;
import android.content.pm.ResolveInfo;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.zip.*;

public final class MainActivity extends Activity {
    static final int CREAM=0xfffff5db, QUIET=0xffb1c9c0, GOLD=0xffffcf84, DARK=0xff142625;
    final ExecutorService io=Executors.newSingleThreadExecutor();
    final ExecutorService covers=Executors.newSingleThreadExecutor();
    Library library;
    JSONObject shelf;
    String selected;
    FrameLayout page;
    LinearLayout body;
    TextView status;
    Reader reader;
    volatile int generation;
    int focus;
    boolean busy,away;
    interface Job { String run() throws Exception; }

    @Override public void onCreate(Bundle state){
        super.onCreate(state);
        getWindow().getDecorView().setSystemUiVisibility(5894);
        library=new Library(getApplicationContext());
        page=new FrameLayout(this);
        page.setBackground(new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff244740,0xff102525,0xff0c1d20}));
        setContentView(page);
        body=column();body.setPadding(dp(44),dp(30),dp(44),dp(21));page.addView(body,new FrameLayout.LayoutParams(-1,-1));
        status=text("",19,CREAM);status.setPadding(dp(25),dp(16),dp(25),dp(16));status.setBackground(shape(0xf5203834,GOLD));
        page.addView(status,new FrameLayout.LayoutParams(-2,-2,Gravity.CENTER));
        Uri u=getIntent().getData();
        task("正在打开书架…",()->{
            library.init();library.folders();
            if(u!=null&&"content".equals(u.getScheme())){library.single(u);selected=Library.SINGLE;}
            return null;
        });
    }
    @Override protected void onPause(){away=true;if(reader!=null)reader.pause();super.onPause();}
    @Override protected void onResume(){super.onResume();away=false;}
    @Override protected void onDestroy(){if(reader!=null)reader.close();io.shutdown();covers.shutdownNow();super.onDestroy();}
    int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    TextView text(String s,int size,int color){
        TextView t=new TextView(this);t.setTextSize(size);t.setTextColor(color);t.setText(s);t.setIncludeFontPadding(false);return t;
    }
    LinearLayout column(){LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);return l;}
    LinearLayout row(){LinearLayout l=new LinearLayout(this);l.setGravity(Gravity.CENTER_VERTICAL);return l;}
    GradientDrawable shape(int color,int border){
        GradientDrawable d=new GradientDrawable();d.setCornerRadius(dp(12));d.setColor(color);d.setStroke(dp(2),border);return d;
    }
    void style(View v,boolean active){
        v.setBackground(shape(active?0xff385649:0xff203a37,active?GOLD:0x24ffffff));
        v.setElevation(active?dp(6):0);
    }
    void interactive(View v,Runnable click){
        style(v,false);v.setFocusable(true);v.setClickable(true);
        v.setOnClickListener(x->{if(!busy)click.run();});
        v.setOnFocusChangeListener((x,on)->{style(x,on);x.animate().scaleX(on?1.025f:1).scaleY(on?1.025f:1).setDuration(120).start();});
    }
    TextView action(LinearLayout bar,String title,Runnable click){
        TextView b=text(title,15,CREAM);interactive(b,click);b.setGravity(Gravity.CENTER);
        b.setPadding(dp(15),dp(10),dp(15),dp(10));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-2,dp(43));lp.setMarginEnd(dp(10));bar.addView(b,lp);return b;
    }
    void toast(String s){Toast.makeText(this,s,Toast.LENGTH_LONG).show();}
    void error(String s){new AlertDialog.Builder(this).setTitle("暂时无法打开").setMessage(s==null?"请检查书包或网络连接":s).setPositiveButton("知道了",null).show();}
    void block(String s){busy=true;status.setText(s);status.setVisibility(View.VISIBLE);}
    void update(String s){runOnUiThread(()->{if(busy)status.setText(s);});}
    void unblock(){busy=false;status.setVisibility(View.GONE);}
    void task(String label,Job work){
        block(label);
        io.execute(()->{
            String msg=null,err=null;
            try{msg=work.run();}catch(Exception|LinkageError e){err=problem(e);}
            try{shelf=library.read();}catch(Exception e){err="书架索引读取失败";shelf=new JSONObject();}
            String done=msg,reason=err;
            runOnUiThread(()->{
                if(isDestroyed())return;
                unblock();showShelf();if(reason!=null)error(reason);else if(done!=null)toast(done);
            });
        });
    }
    static String problem(Throwable e){
        for(Throwable t=e;t!=null;t=t.getCause())
            android.util.Log.w("Paperwalk",t.getClass().getName()+" @ "+(t.getStackTrace().length>0?t.getStackTrace()[0]:""));
        if(e instanceof IOException&&e.getMessage()!=null)return e.getMessage();
        if(e instanceof SecurityException)return "无法访问文件夹，请重新添加授权";
        if(e instanceof LinkageError)return "当前电视的系统组件不支持此操作";
        return "无法读取内容，请检查文件、NAS 共享和网络连接";
    }
    static boolean nas(String key){return key!=null&&key.startsWith(Nas.PREFIX);}
    void showShelf(){
        if(shelf==null)return;
        if(selected!=null&&!shelf.has(selected))selected=null;
        body.removeAllViews();int gen=++generation;
        boolean home=selected==null;
        JSONObject group=home?null:shelf.optJSONObject(selected);
        LinearLayout header=row();body.addView(header,new LinearLayout.LayoutParams(-1,dp(48)));
        TextView title=text(home?"纸上漫游":group.optString("name"),28,CREAM);
        title.setSingleLine();title.setEllipsize(TextUtils.TruncateAt.END);title.setTypeface(Typeface.DEFAULT_BOLD);
        header.addView(title,new LinearLayout.LayoutParams(0,-2,1));
        header.addView(text(home?"我的书架   /   "+shelf.length()+" 个合集":(nas(selected)?"局域网  ·  SMB     ":"")+group.optJSONArray("books").length()+" 本",16,GOLD));
        LinearLayout actions=row();body.addView(actions,new LinearLayout.LayoutParams(-1,dp(66)));
        if(home){
            action(actions,"＋  连接 NAS",()->nasDialog(null));
            action(actions,"添加合集文件夹",this::pickFolder);
            action(actions,"导入单本",()->picker(false));
        }else{
            action(actions,"‹  全部合集",this::home);
            action(actions,"▶  连续播放",()->play(0,true));
            if(!Library.SAMPLE.equals(selected)){
                if(!Library.SINGLE.equals(selected))action(actions,"刷新",this::refresh);
                if(nas(selected))action(actions,"连接设置",()->nasDialog(selected));
                action(actions,"重命名",this::rename);action(actions,"移除合集",this::remove);
            }
        }
        ScrollView scroll=new ScrollView(this);scroll.setClipToPadding(false);
        body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout rows=column();scroll.addView(rows);rows.setPadding(dp(3),dp(6),dp(2),dp(12));
        List<String> keys=new ArrayList<>();shelf.keys().forEachRemaining(keys::add);
        keys.remove(Library.SAMPLE);if(shelf.has(Library.SAMPLE))keys.add(Library.SAMPLE);
        int count=home?keys.size():group.optJSONArray("books").length();
        final int pageSize=12,offset=Math.max(0,Math.min(count-1,focus))/pageSize*pageSize;
        int end=Math.min(count,offset+pageSize);
        Map<ImageView,JSONObject> previews=new LinkedHashMap<>();
        LinearLayout strip=null;View first=null;
        int cols=getResources().getDisplayMetrics().widthPixels/dp(1)<800?2:3;
        for(int i=offset;i<end;i++){
            if(i%cols==0){strip=row();rows.addView(strip,new LinearLayout.LayoutParams(-1,-2));}
            final int pos=i;
            String id=home?keys.get(i):selected;
            JSONObject album=shelf.optJSONObject(id);
            JSONArray books=album.optJSONArray("books");
            JSONObject b=books.optJSONObject(home?0:i);
            LinearLayout card=column();
            interactive(card,()->{if(home){selected=id;focus=0;showShelf();}else play(pos,false);});
            card.setPadding(dp(9),dp(9),dp(9),dp(12));
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);lp.setMargins(dp(5),dp(5),dp(7),dp(10));
            strip.addView(card,lp);
            FrameLayout cover=new FrameLayout(this);
            int h=Math.max(90,Math.min(148,Math.round((getResources().getDisplayMetrics().widthPixels/getResources().getDisplayMetrics().density-100)/cols*.49f)));
            card.addView(cover,new LinearLayout.LayoutParams(-1,dp(h)));
            if(b!=null&&b.has("id")){
                ImageView pic=new ImageView(this);pic.setScaleType(ImageView.ScaleType.CENTER_CROP);cover.addView(pic,new FrameLayout.LayoutParams(-1,-1));
                covers.execute(()->{
                    if(gen!=generation)return;
                    try(ZipFile z=new ZipFile(library.book(b));InputStream in=z.getInputStream(z.getEntry("cover.jpg"))){
                        BitmapFactory.Options o=new BitmapFactory.Options();o.inSampleSize=2;
                        Bitmap art=BitmapFactory.decodeStream(in,null,o);
                        runOnUiThread(()->{if(gen==generation)pic.setImageBitmap(art);});
                    }catch(Exception ignored){}
                });
            }else if(b!=null){
                cover.setBackground(new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff457870,0xff22423e}));
                ImageView logo=new ImageView(this);logo.setImageResource(R.drawable.mark);
                cover.addView(logo,new FrameLayout.LayoutParams(dp(105),dp(85),Gravity.CENTER));
                TextView tag=text(home?"NAS":String.format(Locale.US,"%02d",i+1),16,CREAM);
                tag.setPadding(dp(13),dp(10),0,0);cover.addView(tag);
                ImageView pic=new ImageView(this);pic.setScaleType(ImageView.ScaleType.CENTER_CROP);
                cover.addView(pic,new FrameLayout.LayoutParams(-1,-1));
                File cache=library.thumbnail(id,b);
                if(cache.isFile())covers.execute(()->setPreview(cache,pic,gen));
                else if(!home)previews.put(pic,b);
            }
            TextView name=text(home?album.optString("name"):b.optString("title"),18,CREAM);
            name.setSingleLine();name.setEllipsize(TextUtils.TruncateAt.END);name.setPadding(dp(6),dp(10),dp(6),0);
            card.addView(name);
            String note=home?books.length()+" 本   ·   "+(nas(id)?"绿联 NAS / SMB":"本地书架"):
                (b.has("seconds")?Math.round(b.optDouble("seconds"))+" 秒   ·   "+b.optJSONArray("starts").length()+" 幕":"从 NAS 播放");
            TextView desc=text(note,13,QUIET);desc.setPadding(dp(6),dp(4),0,0);card.addView(desc);
            if(i==Math.min(focus,count-1))first=card;
        }
        if(!previews.isEmpty())remotePreviews(selected,group,previews,gen);
        if(end%cols!=0)for(int i=end%cols;i<cols;i++)strip.addView(new View(this),new LinearLayout.LayoutParams(0,1,1));
        if(count>pageSize){
            LinearLayout pages=row();body.addView(pages,new LinearLayout.LayoutParams(-1,dp(50)));
            if(offset>0)action(pages,"上一页",()->{focus=offset-pageSize;showShelf();});
            if(end<count)action(pages,"下一页",()->{focus=offset+pageSize;showShelf();});
            pages.addView(text((offset+1)+" – "+end+" / "+count,14,QUIET));
        }
        body.addView(text(home?"方向键选择     确认打开     支持 SMB 共享文件夹和本机 .pbook":"确认播放     左右快进退     上下切幕     菜单键切换字幕     返回退出",14,QUIET));
        if(first!=null)first.requestFocus();else actions.getChildAt(0).requestFocus();
    }
    void setPreview(File file,ImageView target,int gen){
        if(gen!=generation||!file.isFile())return;
        BitmapFactory.Options o=new BitmapFactory.Options();o.inJustDecodeBounds=true;
        BitmapFactory.decodeFile(file.getPath(),o);
        if(o.outWidth<=0||o.outHeight<=0)return;
        o.inJustDecodeBounds=false;o.inSampleSize=1;
        while(Math.max(o.outWidth,o.outHeight)/o.inSampleSize>960)o.inSampleSize*=2;
        Bitmap bmp=BitmapFactory.decodeFile(file.getPath(),o);
        if(bmp!=null)runOnUiThread(()->{if(gen==generation)target.setImageBitmap(bmp);});
    }
    void remotePreviews(String key,JSONObject group,Map<ImageView,JSONObject> items,int gen){
        covers.execute(()->{
            if(gen!=generation)return;
            try{
                Nas.Address a=new Nas.Address(key.substring(Nas.PREFIX.length()),group.getString("user"));
                try(Nas nas=new Nas(a,Nas.password(a,group))){
                    for(Map.Entry<ImageView,JSONObject> e:items.entrySet()){
                        if(gen!=generation)return;
                        File dest=library.thumbnail(key,e.getValue());
                        try{nas.preview(e.getValue(),dest);setPreview(dest,e.getKey(),gen);}catch(Exception ignored){}
                    }
                }
            }catch(Exception|LinkageError ignored){} // Offline and older books keep the numbered fallback.
        });
    }
    void home(){selected=null;focus=0;showShelf();}
    void picker(boolean folder){
        Intent intent=new Intent(folder?Intent.ACTION_OPEN_DOCUMENT_TREE:Intent.ACTION_OPEN_DOCUMENT);
        if(!folder)intent.addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        ResolveInfo ri=getPackageManager().resolveActivity(intent,0);
        if(ri==null||ri.activityInfo.packageName.contains("frameworkpackagestubs")){
            if(folder){folderHelp();return;}
            intent=new Intent(Intent.ACTION_GET_CONTENT).setType("*/*");
        }
        try{startActivityForResult(intent,folder?11:12);}catch(ActivityNotFoundException e){folderHelp();}
    }
    void folderHelp(){
        new AlertDialog.Builder(this).setTitle("添加本地合集").setMessage("这台电视没有可用的系统文件选择器。可以直接连接 NAS，或将整套书复制到电视的下列目录后，再选「添加合集文件夹」。\n\nAndroid/data/cn.paperwalk.tv/files/Books/合集名/")
            .setPositiveButton("连接 NAS",(d,w)->nasDialog(null)).setNegativeButton("返回",null).show();
    }
    void pickFolder(){
        List<File> dirs=library.folders();if(dirs.isEmpty()){picker(true);return;}
        List<String> list=new ArrayList<>();for(File f:dirs)list.add(f.getName());list.add("浏览系统文件夹…");
        new AlertDialog.Builder(this).setTitle("添加合集文件夹").setItems(list.toArray(new String[0]),(d,i)->{
            if(i==dirs.size())picker(true);else local(Uri.fromFile(dirs.get(i)).toString());
        }).show();
    }
    @Override protected void onActivityResult(int code,int result,Intent data){
        super.onActivityResult(code,result,data);
        if(result!=RESULT_OK||data==null||data.getData()==null)return;
        Uri uri=data.getData();if(!"content".equals(uri.getScheme()))return;
        if(code==11){
            try{getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);}catch(SecurityException ignored){}
            local(uri.toString());
        }else if(code==12)task("正在校验书包…",()->{library.single(uri);selected=Library.SINGLE;focus=0;return "已加入书架";});
    }
    void local(String key){
        task("正在扫描文件夹…",()->{String result=library.folder(key,this::update);selected=key;focus=0;return result;});
    }
    void refresh(){
        String id=selected;
        if(!nas(id)){local(id);return;}
        task("正在刷新 NAS…",()->{
            JSONObject album=shelf.getJSONObject(id);
            Nas.Address a=new Nas.Address(id.substring(Nas.PREFIX.length()),album.getString("user"));
            library.addNas(a,Nas.password(a,album),this::update);return "合集已更新";
        });
    }
    EditText field(LinearLayout form,String hint,String initial,boolean password){
        EditText box=new EditText(this);box.setHint(hint);box.setSingleLine();box.setTextSize(16);
        box.setInputType(InputType.TYPE_CLASS_TEXT|(password?InputType.TYPE_TEXT_VARIATION_PASSWORD:InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS));
        box.setText(initial);form.addView(box,new LinearLayout.LayoutParams(-1,dp(49)));return box;
    }
    void nasDialog(String key){
        boolean edit=key!=null;
        LinearLayout form=column();form.setPadding(dp(24),dp(12),dp(24),0);
        form.addView(text("在绿联 NAS 开启 SMB 后，填写局域网地址和共享文件夹名。",15,QUIET));
        EditText addr=field(form,"例  192.168.1.20/绘本",edit?key.substring(Nas.PREFIX.length()):"",false);
        EditText user=field(form,"NAS 用户名",edit?shelf.optJSONObject(key).optString("user"):"",false);
        EditText pass=field(form,"NAS 密码","",true);
        if(edit)addr.setEnabled(false);
        form.addView(text("建议使用只读账号。登录信息保存在本机，移除合集时清除。",13,QUIET));
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle(edit?"更新 NAS 登录信息":"连接绿联 NAS  ·  SMB").setView(form)
            .setPositiveButton(edit?"更新":"浏览文件夹",null).setNegativeButton("返回",null).create();
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.setOnDismissListener(d->{pass.setText("");dialog.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);});
        dialog.show();
        dialog.getButton(-1).setOnClickListener(v->{
            try{
                Nas.Address a=new Nas.Address(addr.getText().toString(),user.getText().toString());
                String pw=pass.getText().toString();pass.setText("");dialog.dismiss();
                if(edit)importNas(a,pw);else browse(a,pw);
            }catch(Exception e){toast(e.getMessage());}
        });
    }
    void browse(Nas.Address a,String pw){
        block("正在读取共享目录…");
        io.execute(()->{
            try(Nas nas=new Nas(a,pw)){
                List<String> paths=nas.subfolders(a.folder);
                runOnUiThread(()->{
                    if(isDestroyed())return;unblock();
                    List<String> labels=new ArrayList<>();labels.add("＋  将当前文件夹添加为合集");
                    if(!a.folder.isEmpty())labels.add("‹  上一级");
                    for(String s:paths)labels.add("▸  "+s);
                    new AlertDialog.Builder(this).setTitle(a.path()).setItems(labels.toArray(new String[0]),(d,i)->{
                        if(i==0){importNas(a,pw);return;}
                        String dir;
                        if(!a.folder.isEmpty()&&i==1)dir=a.folder.substring(0,Math.max(0,a.folder.lastIndexOf('/')));
                        else dir=Nas.join(a.folder,paths.get(i-(a.folder.isEmpty()?1:2)));
                        try{browse(new Nas.Address(a.root()+"/"+dir,a.user),pw);}catch(Exception e){error(e.getMessage());}
                    }).setNegativeButton("取消",null).show();
                });
            }catch(Exception|LinkageError e){runOnUiThread(()->{if(!isDestroyed()){unblock();error(problem(e));}});}
        });
    }
    void importNas(Nas.Address a,String pw){
        task("正在添加 NAS 合集…",()->{library.addNas(a,pw,this::update);selected=a.id();focus=0;return "已添加到书架";});
    }
    void rename(){
        LinearLayout form=column();form.setPadding(dp(22),0,dp(22),0);
        String key=selected;EditText box=field(form,"合集名称",shelf.optJSONObject(key).optString("name"),false);
        new AlertDialog.Builder(this).setTitle("重命名合集").setView(form).setPositiveButton("保存",(d,i)->{
            String n=box.getText().toString().trim();if(!n.isEmpty())task("正在保存…",()->{library.rename(key,n);return null;});
        }).setNegativeButton("取消",null).show();
    }
    void remove(){
        String key=selected;
        new AlertDialog.Builder(this).setTitle("从书架移除合集？").setMessage("只移除电视上的合集和不再使用的副本，原文件夹中的绘本会保留。")
            .setNegativeButton("取消",null).setPositiveButton("移除",(d,i)->task("正在移除…",()->{
                library.remove(key);selected=null;focus=0;return "已从书架移除";})).show();
    }
    void play(int pos,boolean all){
        String key=selected;JSONObject album=shelf.optJSONObject(key);focus=pos;
        Reader view=new Reader(this,()->{
            boolean next=all&&pos+1<album.optJSONArray("books").length()&&!away;
            stopReading(!next);if(next)play(pos+1,true);
        });
        reader=view;page.addView(view,new FrameLayout.LayoutParams(-1,-1));body.setVisibility(View.GONE);
        if(nas(key))view.loading.setText("正在从 NAS 读取绘本…");
        io.execute(()->{
            try{
                File file=library.stage(key,album,pos);
                JSONObject book=album.getJSONArray("books").getJSONObject(pos);
                runOnUiThread(()->{if(reader==view&&!view.closed)view.load(file,book);});
            }catch(Exception|LinkageError e){runOnUiThread(()->{if(reader==view)playError(problem(e));});}
        });
    }
    void playError(String s){stopReading(true);error(s);}
    void stopReading(boolean show){
        if(reader!=null){
            Reader r=reader;reader=null;r.close();page.removeView(r);
            if(nas(selected))io.execute(()->new File(getCacheDir(),"nas-current.pbook").delete());
        }
        if(show){body.setVisibility(View.VISIBLE);showShelf();}
    }
    @Override public boolean dispatchKeyEvent(KeyEvent event){
        int k=event.getKeyCode();
        if(k==KeyEvent.KEYCODE_VOLUME_UP||k==KeyEvent.KEYCODE_VOLUME_DOWN||k==KeyEvent.KEYCODE_VOLUME_MUTE)return super.dispatchKeyEvent(event);
        if(reader!=null&&k!=KeyEvent.KEYCODE_BACK){
            if(event.getAction()==KeyEvent.ACTION_DOWN&&event.getRepeatCount()==0)reader.key(k);
            return true;
        }
        return super.dispatchKeyEvent(event);
    }
    @Override public void onBackPressed(){
        if(reader!=null)stopReading(true);
        else if(!busy){if(selected!=null)home();else super.onBackPressed();}
    }
}
