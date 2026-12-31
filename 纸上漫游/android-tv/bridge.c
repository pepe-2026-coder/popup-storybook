#include <jni.h>
#include <android/bitmap.h>
#include <stdio.h>
#include "pbook_core.h"

extern PbookDecoder *pbook_tv_open(const char *,const char *);
extern PbookBytes pbook_tv_verify(const char *);
extern int pbook_tv_render(const PbookDecoder *,uint32_t,int,uint32_t,uint32_t,uint32_t,void *);
#define API(name) JNICALL Java_cn_paperwalk_tv_Bridge_##name
#define HANDLE(h) ((PbookDecoder *)(intptr_t)(h))

static jbyteArray bytes(JNIEnv *env, PbookBytes value) {
    if (!value.ptr) return NULL;
    jbyteArray b = (*env)->NewByteArray(env,(jsize)value.len);
    if (b) (*env)->SetByteArrayRegion(env,b,0,(jsize)value.len,(const jbyte *)value.ptr);
    pbook_free(value);
    return b;
}

JNIEXPORT jbyteArray API(error)(JNIEnv *e,jclass cls) {
    return bytes(e,pbook_error());
}
JNIEXPORT jbyteArray API(verify)(JNIEnv *e,jclass cls,jstring path) {
    const char *p=(*e)->GetStringUTFChars(e,path,0);
    if(!p) return NULL;
    PbookBytes result=pbook_tv_verify(p);
    (*e)->ReleaseStringUTFChars(e,path,p);
    return bytes(e,result);
}
JNIEXPORT jlong API(open)(JNIEnv *e,jclass cls,jstring path,jstring cache) {
    const char *p=(*e)->GetStringUTFChars(e,path,0);
    if(!p) return 0;
    const char *dir=(*e)->GetStringUTFChars(e,cache,0);
    PbookDecoder *d=dir?pbook_tv_open(p,dir):NULL;
    if(dir) (*e)->ReleaseStringUTFChars(e,cache,dir);
    (*e)->ReleaseStringUTFChars(e,path,p);
    return (jlong)(intptr_t)d;
}
JNIEXPORT jboolean API(sound)(JNIEnv *e,jclass cls,jlong h,jstring path) {
    PbookBytes b=pbook_audio(HANDLE(h),0);
    if(!b.ptr) return JNI_FALSE;
    const char *p=(*e)->GetStringUTFChars(e,path,0);
    FILE *out=p?fopen(p,"wb"):NULL;
    int ok=out && fwrite(b.ptr,1,b.len,out)==b.len;
    if(out && fclose(out)!=0) ok=0;
    if(p) (*e)->ReleaseStringUTFChars(e,path,p);
    pbook_free(b);
    return ok?JNI_TRUE:JNI_FALSE;
}
JNIEXPORT jboolean API(render)(JNIEnv *e,jclass cls,jlong h,jint f,jboolean cc,jobject image) {
    AndroidBitmapInfo info;
    void *pixels=NULL;
    if(AndroidBitmap_getInfo(e,image,&info)!=0 || info.format!=ANDROID_BITMAP_FORMAT_RGBA_8888
        || AndroidBitmap_lockPixels(e,image,&pixels)!=0) return JNI_FALSE;
    int ok=pbook_tv_render(HANDLE(h),f,cc,info.width,info.height,info.stride,pixels);
    AndroidBitmap_unlockPixels(e,image);
    return ok?JNI_TRUE:JNI_FALSE;
}
JNIEXPORT void API(close)(JNIEnv *e,jclass cls,jlong h) {
    pbook_close(HANDLE(h));
}
