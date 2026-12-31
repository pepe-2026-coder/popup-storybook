package cn.paperwalk.tv;

import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.util.AtomicFile;
import org.json.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

// All I/O runs on the activity's serial executor. Only the app-owned store
// is writable. A complete new index is committed after each import.
final class Library {
    static final String SAMPLE="asset:mimi", SINGLE="single:";
    final Context context;
    final ContentResolver resolver;
    final AtomicFile index;
    final File objects;
    interface Status { void show(String text); }
    static final class Entry {
        final String name;
        final Uri uri;
        Entry(String n,Uri u){name=n;uri=u;}
    }

    Library(Context app) {
        context=app;
        resolver=app.getContentResolver();
        objects=new File(app.getFilesDir(),"objects");
        index=new AtomicFile(new File(app.getFilesDir(),"shelf.json"));
    }
    JSONObject read() throws Exception {
        if(!index.getBaseFile().exists() && !new File(index.getBaseFile()+".bak").exists())return new JSONObject();
        return new JSONObject(new String(index.readFully(),StandardCharsets.UTF_8));
    }
    private void save(JSONObject shelf) throws Exception {
        FileOutputStream stream=index.startWrite();
        try{
            stream.write(shelf.toString().getBytes(StandardCharsets.UTF_8));
            index.finishWrite(stream);
        }catch(Exception e){index.failWrite(stream);throw e;}
    }
    private void prune(JSONObject shelf) throws Exception {
        HashSet<String> live=new HashSet<>();
        for(Iterator<String> it=shelf.keys();it.hasNext();){
            JSONArray a=shelf.getJSONObject(it.next()).getJSONArray("books");
            for(int i=0;i<a.length();i++)if(a.getJSONObject(i).has("id"))live.add(a.getJSONObject(i).getString("id")+".pbook");
        }
        File[] all=objects.listFiles();
        if(all!=null)for(File f:all)if(!live.contains(f.getName())&&f.isFile())f.delete();
    }
    File book(JSONObject b) {return new File(objects,b.optString("id")+".pbook");}
    JSONObject init() throws Exception {
        objects.mkdirs();
        new File(context.getCacheDir(),"nas-current.pbook").delete();
        JSONObject shelf=read();prune(shelf);
        if(!shelf.has(SAMPLE)){
            JSONObject b=store(context.getAssets().open("sample.pbook"));
            shelf.put(SAMPLE,group("绘本示例",new JSONArray().put(b)));
            save(shelf);
        }
        return shelf;
    }
    private JSONObject group(String name,JSONArray books)throws JSONException {
        return new JSONObject().put("name",name).put("books",books);
    }
    private JSONObject store(InputStream source) throws Exception {
        if(source==null)throw new IOException("无法读取文件");
        File tmp=File.createTempFile("adding-", ".part",objects);
        try {
            MessageDigest sha=MessageDigest.getInstance("SHA-256");
            try(InputStream in=source; OutputStream out=new BufferedOutputStream(new FileOutputStream(tmp))){
                byte[] buf=new byte[65536];int len;long total=0;
                while((len=in.read(buf))!=-1){
                    if((total+=len)>(550L<<20))throw new IOException("超过书包大小上限");
                    out.write(buf,0,len);sha.update(buf,0,len);
                }
            }
            StringBuilder id=new StringBuilder();
            for(byte b:sha.digest())id.append(String.format(Locale.ROOT,"%02x",b&255));
            JSONObject b=describe(tmp).put("id",id.toString());
            File dest=book(b);
            if(!dest.isFile()&&!tmp.renameTo(dest))throw new IOException("电视可用空间不足");
            return b;
        } finally {tmp.delete();}
    }
    private JSONObject describe(File file)throws Exception{
        byte[] detail=Bridge.verify(file.getPath());
        if(detail==null)throw Bridge.problem("无效的书包");
        JSONObject m=new JSONObject(new String(detail,StandardCharsets.UTF_8));
        JSONArray chapters=m.getJSONArray("chapters"), starts=new JSONArray();
        for(int i=0;i<chapters.length();i++)starts.put(chapters.getJSONObject(i).getDouble("start"));
        return new JSONObject().put("title",m.getString("title"))
            .put("fps",m.getInt("fps")).put("frames",m.getInt("frames")).put("starts",starts)
            .put("seconds",m.getDouble("seconds")).put("episode",m.optInt("episode",0));
    }
    void addNas(Nas.Address address,String password,Status status)throws Exception{
        String id=address.id();
        JSONObject shelf=read(),old=shelf.optJSONObject(id);
        try(Nas nas=new Nas(address,password)){
            JSONArray books=nas.scan(address.folder,old==null?null:old.getJSONArray("books"),status);
            String name=old==null?address.path().substring(address.path().lastIndexOf('/')+1):old.getString("name");
            save(shelf.put(id,group(name,books).put("user",address.user).put("login",Nas.seal(address,password))));
        }
    }
    File thumbnail(String key,JSONObject b){
        String tag=key+"\n"+b.optString("remote")+"\n"+b.optString("stamp");
        return new File(context.getCacheDir(),"shelf-"+UUID.nameUUIDFromBytes(tag.getBytes(StandardCharsets.UTF_8))+".jpg");
    }
    // Only the selected book is staged for the random-access ZIP decoder.
    File stage(String key,JSONObject album,int pos)throws Exception{
        JSONObject item=album.getJSONArray("books").getJSONObject(pos);
        if(!key.startsWith(Nas.PREFIX))return book(item);
        Nas.Address address=new Nas.Address(key.substring(Nas.PREFIX.length()),album.getString("user"));
        File tmp=new File(context.getCacheDir(),"nas-current.pbook");
        String path=item.getString("remote");
        if(!address.folder.isEmpty()&&!path.startsWith(address.folder+"/"))throw new IOException("书包已不在该合集");
        try(Nas nas=new Nas(address,Nas.password(address,album))){
            nas.copy(path,tmp);
        }
        JSONObject b=describe(tmp).put("remote",path).put("stamp",item.getString("stamp"));
        try{Nas.saveCover(tmp,thumbnail(key,b));}catch(IOException ignored){}
        album.getJSONArray("books").put(pos,b);
        JSONObject shelf=read();
        if(shelf.has(key))save(shelf.put(key,album));
        return tmp;
    }
    void single(Uri uri)throws Exception {
        JSONObject shelf=read();
        JSONObject item=store(resolver.openInputStream(uri));
        JSONObject catalog=shelf.optJSONObject(SINGLE);
        if(catalog==null)catalog=group("单本绘本",new JSONArray());
        JSONArray books=catalog.getJSONArray("books");
        for(int i=0;i<books.length();i++)if(books.getJSONObject(i).getString("id").equals(item.getString("id")))return;
        books.put(item);
        save(shelf.put(SINGLE,catalog));
    }
    static boolean isBook(String name){return name.toLowerCase(Locale.ROOT).endsWith(".pbook");}
    static final String[] FIELDS={Document.COLUMN_DOCUMENT_ID,Document.COLUMN_DISPLAY_NAME,Document.COLUMN_MIME_TYPE};
    private String scanTree(Uri tree,List<Entry> files)throws Exception {
        String root=DocumentsContract.getTreeDocumentId(tree);
        String name="新合集";
        try(Cursor c=resolver.query(DocumentsContract.buildDocumentUriUsingTree(tree,root),FIELDS,null,null,null)){
            if(c!=null&&c.moveToFirst())name=c.getString(1);
        }
        Set<String> seen=new HashSet<>();
        ArrayDeque<String> dirs=new ArrayDeque<>();
        dirs.add(root);
        while(!dirs.isEmpty()){
            String id=dirs.remove();
            if(!seen.add(id))continue;
            if(seen.size()>4096||files.size()>5000)throw new IOException("请选择更具体的合集文件夹");
            Uri children=DocumentsContract.buildChildDocumentsUriUsingTree(tree,id);
            try(Cursor c=resolver.query(children,FIELDS,null,null,null)){
                if(c==null)throw new IOException("目录读取失败");
                while(c.moveToNext()){
                    String label=c.getString(1),child=c.getString(0);
                    if(Document.MIME_TYPE_DIR.equals(c.getString(2)))dirs.add(child);
                    else if(label!=null&&isBook(label))files.add(new Entry(label,DocumentsContract.buildDocumentUriUsingTree(tree,child)));
                }
            }
        }
        return name;
    }
    List<File> folders(){
        List<File> out=new ArrayList<>();
        for(File root:context.getExternalFilesDirs("Books")){
            if(root==null)continue;
            root.mkdirs();
            File[] children=root.listFiles();boolean loose=false;
            if(children!=null)for(File f:children){
                if(f.isDirectory())out.add(f);
                else if(isBook(f.getName()))loose=true;
            }
            if(loose)out.add(root);
        }
        Collections.sort(out);
        return out;
    }
    private String scanLocal(Uri uri,List<Entry> files)throws Exception{
        File root=new File(uri.getPath()).getCanonicalFile();
        if(!folders().contains(root))throw new IOException("找不到原文件夹，请确认存储设备已连接");
        ArrayDeque<File> dirs=new ArrayDeque<>();dirs.add(root);
        int count=0;
        while(!dirs.isEmpty()){
            if(++count>4096||files.size()>5000)throw new IOException("请选择更具体的合集文件夹");
            File[] children=dirs.remove().listFiles();
            if(children==null)throw new IOException("目录读取失败");
            for(File f:children){
                if(!f.equals(f.getCanonicalFile()))continue;
                if(f.isDirectory())dirs.add(f);
                else if(isBook(f.getName()))files.add(new Entry(f.getName(),Uri.fromFile(f)));
            }
        }
        return root.getName();
    }
    String folder(String key,Status status)throws Exception {
        Uri uri=Uri.parse(key);
        List<Entry> files=new ArrayList<>();
        String name="file".equals(uri.getScheme())?scanLocal(uri,files):scanTree(uri,files);
        if(files.isEmpty())throw new IOException("文件夹内未找到 .pbook，原书架已保留");
        files.sort((a,b)->a.name.compareToIgnoreCase(b.name));
        Set<String> seen=new HashSet<>();
        List<JSONObject> result=new ArrayList<>();
        JSONObject shelf=read();
        int index=0,invalid=0;
        try{
            for(Entry e:files){
                status.show("正在添加  "+(++index)+" / "+files.size()+"    "+e.name);
                JSONObject b;
                try{b=store(resolver.openInputStream(e.uri));}
                catch(IOException|JSONException ex){
                    if(shelf.has(key)||objects.getUsableSpace()<16777216)throw new IOException("未更新，原合集已保留 · "+e.name+" · "+ex.getMessage());
                    invalid++;continue;
                }
                if(seen.add(b.optString("id")))result.add(b);
            }
            if(result.isEmpty())throw new IOException("没有通过校验的绘本，原书架已保留");
            if(shelf.has(key))name=shelf.getJSONObject(key).getString("name");
            result.sort((a,b)->Integer.compare(a.optInt("episode"),b.optInt("episode")));
            shelf.put(key,group(name,new JSONArray(result)));
            save(shelf);
            return "已收录 "+result.size()+" 本"+(invalid>0?"，跳过 "+invalid+" 本无效书包":"");
        }finally{prune(read());}
    }
    void rename(String key,String name)throws Exception {
        JSONObject shelf=read();shelf.getJSONObject(key).put("name",name);save(shelf);
    }
    void remove(String key)throws Exception{
        if(SAMPLE.equals(key))return;
        JSONObject shelf=read();JSONArray books=shelf.getJSONObject(key).getJSONArray("books");
        shelf.remove(key);save(shelf);prune(shelf);
        if(key.startsWith(Nas.PREFIX))for(int i=0;i<books.length();i++)thumbnail(key,books.getJSONObject(i)).delete();
        if(key.startsWith("content:"))try{
            resolver.releasePersistableUriPermission(Uri.parse(key),Intent.FLAG_GRANT_READ_URI_PERMISSION);
        }catch(SecurityException ignored){}
    }
}
