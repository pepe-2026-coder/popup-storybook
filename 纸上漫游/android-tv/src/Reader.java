package cn.paperwalk.tv;

import android.graphics.*;
import android.media.*;
import android.os.*;
import android.view.*;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

// Bitmap ownership moves from worker to main thread. Native handles are closed
// only after the whole decode queue has stopped, including cancelled seeks.
final class Reader extends FrameLayout implements Runnable {
    final MainActivity activity;
    final ImageView image;
    final TextView panel,loading;
    final File wav;
    final Handler main=new Handler(Looper.getMainLooper());
    final ExecutorService pool=Executors.newFixedThreadPool(Math.min(3,Math.max(2,Runtime.getRuntime().availableProcessors()-1)));
    final TreeMap<Integer,Bitmap> ready=new TreeMap<>();
    final Set<Integer> pending=new HashSet<>();
    final ArrayDeque<Bitmap> spare=new ArrayDeque<>();
    MediaPlayer audio;
    volatile long handle;
    volatile boolean closed;
    volatile int revision;
    int fps,frames,duration,frame=-1,side=720,seen=-1,count,late;
    Bitmap shown;
    JSONArray starts;
    String title;
    boolean paused,priming=true,cc=true,seeking;
    long gate,hideAt;
    final Runnable finish;

    Reader(MainActivity activity, Runnable finish){
        super(activity);this.activity=activity;this.finish=finish;
        wav=new File(activity.getCacheDir(),"voice-"+System.nanoTime()+".wav");
        setBackgroundColor(Color.BLACK);
        setKeepScreenOn(true);
        image=new ImageView(activity);image.setScaleType(ImageView.ScaleType.FIT_CENTER);
        addView(image,new LayoutParams(-1,-1));
        loading=activity.text("正在打开绘本…",20,MainActivity.CREAM);
        addView(loading,new LayoutParams(-2,-2,Gravity.CENTER));
        panel=activity.text("",15,MainActivity.CREAM);panel.setBackgroundColor(0xd4102323);panel.setGravity(Gravity.CENTER);
        panel.setPadding(0,activity.dp(12),0,activity.dp(12));
        // Keep the subtitle band readable while paused or seeking.
        addView(panel,new LayoutParams(-1,-2,Gravity.TOP));panel.setVisibility(GONE);
        if(Runtime.getRuntime().maxMemory()<170L*1024*1024)side=540;
    }
    void load(File file,JSONObject b){
        if(closed)return;
        title=b.optString("title");fps=b.optInt("fps");frames=b.optInt("frames");starts=b.optJSONArray("starts");
        if(fps<1||frames<1||starts==null||starts.length()==0){fail("书包的时间轴不完整");return;}
        pool.execute(()->{
            try{
                handle=Bridge.open(file.getPath(),activity.getCacheDir().getPath());
                if(handle==0)throw Bridge.problem("无法打开绘本");
                if(closed)return;
                if(!Bridge.sound(handle,wav.getPath()))throw Bridge.problem("准备声音失败");
                main.post(this::start);
            }catch(Exception|LinkageError e){main.post(()->fail(e.getMessage()));}
        });
    }
    void start(){
        if(closed)return;
        try{
            audio=new MediaPlayer();
            audio.setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build());
            audio.setDataSource(wav.getPath());
            audio.setOnCompletionListener(m->{if(!closed)finish.run();});
            audio.setOnErrorListener((m,w,x)->{fail("音轨读取失败");return true;});
            audio.setOnSeekCompleteListener(m->{seeking=false;gate=SystemClock.uptimeMillis();});
            audio.setOnPreparedListener(m->{
                if(closed)return;
                duration=m.getDuration();gate=SystemClock.uptimeMillis();postOnAnimation(this);
            });
            audio.prepareAsync();
        }catch(Exception e){fail(e.getMessage());}
    }
    void fail(String reason){if(!closed)activity.playError(reason);}
    void recycleLater(Bitmap b){if(b!=null&&b.getHeight()==side&&spare.size()<10)spare.addLast(b);}
    void request(int n){
        pending.add(n);
        final int gen=revision,size=side;
        final boolean captions=cc;
        Bitmap reuse=spare.size()>1?spare.removeFirst():null;
        pool.execute(()->{
            if(closed||revision!=gen)return;
            try{
                Bitmap bmp=reuse!=null?reuse:Bitmap.createBitmap(size*16/9,size,Bitmap.Config.ARGB_8888);
                if(!Bridge.render(handle,n,captions,bmp))throw Bridge.problem("画面读取失败");
                main.post(()->{
                    if(closed||gen!=revision)return;
                    pending.remove(n);
                    if(n<=frame)recycleLater(bmp);else ready.put(n,bmp);
                });
            }catch(Exception|OutOfMemoryError e){main.post(()->{if(gen==revision)fail(e.getMessage());});}
        });
    }
    public void run(){
        if(closed)return;
        if(!seeking){
            int ms=audio.getCurrentPosition(), wanted=Math.min(frames-1,ms*fps/1000);
            long now=SystemClock.uptimeMillis();
            Map.Entry<Integer,Bitmap> best=ready.floorEntry(wanted);
            if(best!=null&&best.getKey()>frame){
                frame=best.getKey();Bitmap next=best.getValue();
                ready.remove(frame);
                while(!ready.isEmpty()&&ready.firstKey()<frame)recycleLater(ready.pollFirstEntry().getValue());
                image.setImageBitmap(next);recycleLater(shown);shown=next;loading.setVisibility(GONE);
            }
            int ahead=side>720?6:8;
            for(int i=Math.max(wanted,frame+1);i<Math.min(frames,wanted+ahead)&&pending.size()<4;i++)
                if(!ready.containsKey(i)&&!pending.contains(i))request(i);
            if(priming&&frame==wanted&&!paused){
                int n=wanted+1,until=Math.min(frames,wanted+Math.min(6,ahead));
                while(n<until&&ready.containsKey(n))n++;
                if(n==until||now-gate>=750){priming=false;audio.start();}
            }
            if(!priming&&!paused&&seen!=wanted){
                seen=wanted;count++;
                if(wanted-frame>=2)late++;
                if(count>=24){
                    if(late>4&&side>360){side=side>540?540:360;spare.clear();}
                    late=count=0;
                }
            }
            if(now>hideAt&&!paused)panel.setVisibility(GONE);
            else if(panel.getVisibility()==VISIBLE)message(ms);
        }
        postOnAnimation(this);
    }
    int chapter(int ms){
        int i=0;while(i+1<starts.length()&&Math.round(starts.optDouble(i+1)*1000)<=ms+1)i++;return i;
    }
    String stamp(int t){return String.format(Locale.ROOT,"%02d:%02d",t/60000,t/1000%60);}
    void message(int ms){
        String text=(paused?"暂停    ":"")+title+"     "+stamp(ms)+" / "+stamp(duration)+"     第 "+(chapter(ms)+1)+" 幕\n"
            +"左右快进退 10 秒      上下切幕      确认暂停      菜单键切换字幕 · "+(cc?"开":"关");
        if(!text.contentEquals(panel.getText()))panel.setText(text);
    }
    void seek(int ms){
        audio.pause();priming=true;seeking=true;revision++;frame=seen=-1;late=count=0;
        for(Bitmap b:ready.values())recycleLater(b);
        ready.clear();pending.clear();
        audio.seekTo(Math.max(0,Math.min(duration-1,ms)),MediaPlayer.SEEK_CLOSEST);
    }
    void pause(){
        if(closed)return;
        paused=true;setKeepScreenOn(false);
        if(duration>0){audio.pause();panel.setVisibility(VISIBLE);}
    }
    void key(int code){
        if(duration<=0||closed)return;
        int ms=audio.getCurrentPosition();
        switch(code){
        case KeyEvent.KEYCODE_MEDIA_PAUSE:pause();break;
        case KeyEvent.KEYCODE_MEDIA_PLAY:if(!paused)break;
        case KeyEvent.KEYCODE_DPAD_CENTER:case KeyEvent.KEYCODE_ENTER:case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:
            if(!paused)pause();
            else{paused=false;setKeepScreenOn(true);if(!priming&&!seeking)audio.start();}
            break;
        case KeyEvent.KEYCODE_DPAD_LEFT:case KeyEvent.KEYCODE_MEDIA_REWIND:seek(ms-10000);break;
        case KeyEvent.KEYCODE_DPAD_RIGHT:case KeyEvent.KEYCODE_MEDIA_FAST_FORWARD:seek(ms+10000);break;
        case KeyEvent.KEYCODE_DPAD_UP:case KeyEvent.KEYCODE_MEDIA_PREVIOUS:
            seek((int)Math.ceil(starts.optDouble(Math.max(0,chapter(ms)-1))*1000));break;
        case KeyEvent.KEYCODE_DPAD_DOWN:case KeyEvent.KEYCODE_MEDIA_NEXT:
            if(chapter(ms)+1<starts.length())seek((int)Math.ceil(starts.optDouble(chapter(ms)+1)*1000));
            else{finish.run();return;}break;
        case KeyEvent.KEYCODE_CAPTIONS:case KeyEvent.KEYCODE_MENU:case KeyEvent.KEYCODE_C:cc=!cc;seek(ms);break;
        default:break;
        }
        hideAt=SystemClock.uptimeMillis()+2600;panel.setVisibility(VISIBLE);message(ms);
    }
    void close(){
        if(closed)return;
        closed=true;revision++;removeCallbacks(this);
        if(audio!=null){audio.release();audio=null;}
        ready.clear();spare.clear();pending.clear();shown=null;image.setImageDrawable(null);
        pool.shutdown();
        activity.io.execute(()->{
            try{
                while(!pool.awaitTermination(2,TimeUnit.SECONDS)){}
                if(handle!=0)Bridge.close(handle);
                wav.delete();
            }catch(InterruptedException e){Thread.currentThread().interrupt();}
        });
    }
}
