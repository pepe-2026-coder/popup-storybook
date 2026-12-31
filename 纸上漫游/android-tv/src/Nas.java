package cn.paperwalk.tv;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import com.hierynomus.msdtyp.AccessMask;
import com.hierynomus.msfscc.fileinformation.FileIdBothDirectoryInformation;
import com.hierynomus.mssmb2.*;
import com.hierynomus.security.bc.BCSecurityProvider;
import com.hierynomus.smbj.*;
import com.hierynomus.smbj.auth.AuthenticationContext;
import com.hierynomus.smbj.share.DiskShare;
import org.json.*;
import java.io.*;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.*;
import java.util.concurrent.TimeUnit;
import java.util.zip.*;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;

// A NAS source has one share and a relative directory. No write or delete
// operations are exposed. Only list entries until the reader selects a title.
final class Nas implements AutoCloseable {
    static final String PREFIX="nas:", ALIAS="cn.paperwalk.tv.smb";
    static final class Address {
        final String host,share,folder,user;
        final int port;
        Address(String address,String user)throws IOException {
            String path=address.trim().replace('\\','/').replaceFirst("(?i)^(smb:)?/+","").replaceAll("/+$","");
            String[] parts=path.split("/");
            if(parts.length<2||!parts[0].matches("[A-Za-z0-9._-]+(:[0-9]{1,5})?")||user.trim().isEmpty())
                throw new IOException("请输入 NAS 地址、共享名和用户名");
            for(int i=1;i<parts.length;i++)if(!safeName(parts[i]))throw new IOException("路径中包含无效的目录名");
            String[] server=parts[0].split(":");
            port=server.length==1?445:Integer.parseInt(server[1]);
            if(port<1||port>65535)throw new IOException("SMB 端口无效");
            host=server[0];share=parts[1];this.user=user.trim();
            folder=String.join("/",Arrays.copyOfRange(parts,2,parts.length));
        }
        String root(){return host+(port==445?"":":"+port)+"/"+share;}
        String path(){return root()+(folder.isEmpty()?"":"/"+folder);}
        String id(){return PREFIX+path();}
    }
    private static boolean safeName(String s){
        return s.length()>0&&!s.equals(".")&&!s.equals("..")&&!s.contains("/")&&!s.contains("\\")&&!s.contains(":");
    }
    private static SecretKey key() throws Exception {
        KeyStore ks=KeyStore.getInstance("AndroidKeyStore");ks.load(null);
        if(ks.containsAlias(ALIAS))return (SecretKey)ks.getKey(ALIAS,null);
        KeyGenerator kg=KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,"AndroidKeyStore");
        kg.init(new KeyGenParameterSpec.Builder(ALIAS,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return kg.generateKey();
    }
    static String seal(Address a,String password)throws Exception{
        Cipher c=Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.ENCRYPT_MODE,key());
        c.updateAAD((a.id()+"\n"+a.user).getBytes(StandardCharsets.UTF_8));
        return Base64.encodeToString(c.getIV(),Base64.NO_WRAP)+"."+Base64.encodeToString(c.doFinal(password.getBytes(StandardCharsets.UTF_8)),Base64.NO_WRAP);
    }
    static String password(Address a,JSONObject group)throws Exception{
        String[] parts=group.getString("login").split("\\.");
        Cipher c=Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.DECRYPT_MODE,key(),new GCMParameterSpec(128,Base64.decode(parts[0],Base64.NO_WRAP)));
        c.updateAAD((a.id()+"\n"+a.user).getBytes(StandardCharsets.UTF_8));
        return new String(c.doFinal(Base64.decode(parts[1],Base64.NO_WRAP)),StandardCharsets.UTF_8);
    }
    private final SMBClient client;
    private final DiskShare disk;
    Nas(Address a,String password)throws Exception{
        InetAddress ip=InetAddress.getByName(a.host);
        byte[] raw=ip.getAddress();
        if(!ip.isSiteLocalAddress()&&!ip.isLinkLocalAddress()&&!(raw.length==16&&(raw[0]&0xfe)==0xfc))
            throw new IOException("请使用局域网内的 NAS 地址");
        SmbConfig config=SmbConfig.builder().withTimeout(18,TimeUnit.SECONDS).withSoTimeout(25,TimeUnit.SECONDS)
            .withSigningRequired(true).withSecurityProvider(new BCSecurityProvider()).build();
        client=new SMBClient(config);
        try{
            String[] un=a.user.split("\\\\",2);
            AuthenticationContext auth=new AuthenticationContext(un[un.length-1],password.toCharArray(),un.length==2?un[0]:null);
            disk=(DiskShare)client.connect(ip.getHostAddress(),a.port).authenticate(auth).connectShare(a.share);
        }catch(Exception e){
            client.close();
            String detail=e instanceof SMBApiException?" · "+((SMBApiException)e).getStatus().name():"";
            throw new IOException("无法连接 NAS，请核对 SMB、共享名和账号权限"+detail,e);
        }
    }
    static String join(String path,String child){return path.isEmpty()?child:path+"/"+child;}
    List<FileIdBothDirectoryInformation> list(String folder){
        List<FileIdBothDirectoryInformation> result=new ArrayList<>();
        for(FileIdBothDirectoryInformation e:disk.list(folder.replace('/','\\'))){
            String n=e.getFileName();
            if(!safeName(n)||n.startsWith(".")||n.startsWith("#")||n.startsWith("@")||(e.getFileAttributes()&0x400)!=0)continue;
            result.add(e);
        }
        android.icu.text.RuleBasedCollator order=(android.icu.text.RuleBasedCollator)
                android.icu.text.Collator.getInstance(Locale.SIMPLIFIED_CHINESE);
        order.setNumericCollation(true);
        result.sort((a,b)->order.compare(a.getFileName(),b.getFileName()));
        return result;
    }
    static boolean dir(FileIdBothDirectoryInformation entry){return (entry.getFileAttributes()&16)!=0;}
    List<String> subfolders(String folder){
        List<String> result=new ArrayList<>();
        for(FileIdBothDirectoryInformation e:list(folder))if(dir(e))result.add(e.getFileName());
        return result;
    }
    JSONArray scan(String folder,JSONArray previous,Library.Status status)throws Exception {
        ArrayDeque<String> dirs=new ArrayDeque<>();dirs.add(folder);
        Map<String,JSONObject> old=new HashMap<>();
        if(previous!=null)for(int i=0;i<previous.length();i++){
            JSONObject b=previous.getJSONObject(i);old.put(b.optString("remote"),b);
        }
        int visited=0;
        JSONArray books=new JSONArray();
        while(!dirs.isEmpty()){
            if(++visited>4096||books.length()>5000)throw new IOException("请选一个更具体的合集目录");
            String path=dirs.remove();
            status.show("正在整理 NAS 合集    "+books.length()+" 本");
            for(FileIdBothDirectoryInformation e:list(path)){
                String n=e.getFileName(),relative=join(path,n);
                if(dir(e)){dirs.add(relative);continue;}
                if(!Library.isBook(n)||e.getEndOfFile()<=0||e.getEndOfFile()>(550L<<20))continue;
                String stamp=e.getLastWriteTime().getWindowsTimeStamp()+"-"+e.getEndOfFile();
                JSONObject b=old.get(relative);
                if(b==null||!stamp.equals(b.optString("stamp")))b=new JSONObject().put("remote",relative)
                    .put("stamp",stamp).put("title",n.substring(0,n.length()-6));
                books.put(b);
            }
        }
        if(books.length()==0)throw new IOException("该目录中没有 .pbook 书包");
        return books;
    }
    private com.hierynomus.smbj.share.File openBook(String path)throws IOException {
        for(String part:path.split("/"))if(!safeName(part))throw new IOException("书包路径无效");
        return disk.openFile(path.replace('/','\\'),EnumSet.of(AccessMask.GENERIC_READ),
                null,SMB2ShareAccess.ALL,SMB2CreateDisposition.FILE_OPEN,EnumSet.of(SMB2CreateOptions.FILE_NON_DIRECTORY_FILE));
    }
    void copy(String path,File dest)throws Exception {
        try(com.hierynomus.smbj.share.File file=openBook(path);
            InputStream in=file.getInputStream();OutputStream out=new BufferedOutputStream(new FileOutputStream(dest))){
            byte[] data=new byte[131072];int n;long total=0;
            while((n=in.read(data))!=-1){
                if((total+=n)>(550L<<20))throw new IOException("绘本过大");
                out.write(data,0,n);
            }
        }
    }
    // The editor writes cover.jpg, manifest.json and the central directory
    // last. Let ZipFile handle the directory and inflation over a sparse file.
    // Skipping a larger/older cover is fine; playback uses the complete file.
    void preview(JSONObject b,File dest)throws Exception{
        String stamp=b.getString("stamp");
        long size=Long.parseLong(stamp.substring(stamp.lastIndexOf('-')+1));
        if(size<100||size>(550L<<20))return;
        File partial=File.createTempFile("cover-", ".part",dest.getParentFile());
        try{
            try(com.hierynomus.smbj.share.File remote=openBook(b.getString("remote"));
                RandomAccessFile out=new RandomAccessFile(partial,"rw")){
                byte[] buf=new byte[65536];
                long offset=Math.max(0,size-192*1024);
                if(offset!=0){
                    if(remote.read(buf,0,0,4)!=4)return;
                    out.write(buf,0,4);out.seek(offset);
                }
                while(offset<size){
                    int n=remote.read(buf,offset,0,(int)Math.min(buf.length,size-offset));
                    if(n<=0)return;
                    out.write(buf,0,n);offset+=n;
                }
            }
            saveCover(partial,dest);
        }finally{partial.delete();}
    }
    static void saveCover(File src,File dest)throws IOException{
        try(ZipFile zip=new ZipFile(src)){
            ZipEntry e=zip.getEntry("cover.jpg");
            if(e==null||e.getSize()<=0||e.getSize()>1024*1024)return;
            byte[] data=new byte[(int)e.getSize()];
            try(DataInputStream in=new DataInputStream(zip.getInputStream(e))){in.readFully(data);}
            CRC32 sum=new CRC32();sum.update(data);if(sum.getValue()!=e.getCrc())return;
            android.util.AtomicFile file=new android.util.AtomicFile(dest);
            FileOutputStream out=file.startWrite();
            try{out.write(data);file.finishWrite(out);}catch(IOException err){file.failWrite(out);throw err;}
        }
    }
    public void close(){client.close();}
}
