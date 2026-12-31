package cn.paperwalk.tv;

import android.graphics.Bitmap;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

final class Bridge {
    static { System.loadLibrary("pbook_tv"); }
    static native byte[] verify(String path);
    static native byte[] error();
    static native long open(String path, String cache);
    static native boolean sound(long decoder, String path);
    static native boolean render(long decoder, int frame, boolean captions, Bitmap target);
    static native void close(long decoder);

    static IOException problem(String fallback) {
        byte[] data=error();
        String detail=data==null?"":new String(data, StandardCharsets.UTF_8);
        return new IOException(detail.isEmpty()?fallback:detail);
    }
}
