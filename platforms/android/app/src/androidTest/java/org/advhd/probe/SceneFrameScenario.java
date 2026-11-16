package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.BitmapDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.PixelCopy;
import android.view.View;
import java.util.Arrays;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Pixel oracle independent of scene timing and player preferences. */
final class SceneFrameScenario {
    static void run(Instrumentation test) {
        Bundle result = new Bundle();
        try {
            Throwable[] failure=new Throwable[1];
            test.runOnMainSync(() -> {
                try {
                for (int[] source : new int[][]{{1280,720},{513,517}}) {
                    int width=source[0],height=source[1];
                    int[] pixels=new int[width*height+2];pixels[0]=width;pixels[1]=height;
                    fill(pixels,0);
                    SceneFrameDrawable scene=new SceneFrameDrawable(test.getTargetContext().getResources(),pixels);
                    compare(test,scene,pixels);
                    Bitmap capture=scene.getBitmap().copy(Bitmap.Config.ARGB_8888,false);
                    int[] before=read(capture);
                    // Cross both a horizontal and vertical boundary, including their sampling halos.
                    for(int y=254;y<259;y++)for(int x=254;x<259;x++)pixels[2+y*width+x]=0xffe8179a;
                    updateMeasured(scene,pixels,tileCount(width,height));compare(test,scene,pixels);
                    updateMeasured(scene,pixels,0);compare(test,scene,pixels);
                    // Sparse edits in the clipped final tile and disjoint corners
                    // must also update the complete CPU image used by saves.
                    pixels[2]=0xff1973bf;pixels[pixels.length-1]=0xff8b25e1;
                    scene.update(pixels);compare(test,scene,pixels);
                    fill(pixels,91);updateMeasured(scene,pixels,0);compare(test,scene,pixels);
                    halo(pixels,false);updateMeasured(scene,pixels,tileCount(width,height));compare(test,scene,pixels);
                    translucent(pixels);updateMeasured(scene,pixels,0);compare(test,scene,pixels);
                    halo(pixels,true);updateMeasured(scene,pixels,tileCount(width,height));compare(test,scene,pixels);
                    updateMeasured(scene,pixels,0);compare(test,scene,pixels);
                    require(Arrays.equals(before,read(capture)),"Independent transition capture changed");
                    capture.recycle();
                }
                } catch(Throwable error) { failure[0]=error; }
            });
            if(failure[0]!=null)throw failure[0];
            result.putString("stream","Full CPU images and software rendering were pixel-exact across source/display sizes, alpha, translucent pixels, boundary/halo edits, unchanged/full changes and independent capture.\n");
        } catch(Throwable error) {
            result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));
            result.putString("error",error.toString());
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static void fill(int[] pixels,int seed) {
        int width=pixels[0],height=pixels[1];
        for(int y=0;y<height;y++)for(int x=0;x<width;x++)
            pixels[2+y*width+x]=0xff000000|((x*13+y*7+seed)&255)<<16|((x*3+y*17+seed)&255)<<8|((x*19+y*11+seed)&255);
    }
    private static void translucent(int[] pixels){for(int i=2;i<pixels.length;i++)pixels[i]=(pixels[i]&0x00ffffff)|((i*13)&255)<<24;}
    private static int tileCount(int width,int height){return ((width+255)/256)*((height+255)/256);}
    private static void halo(int[] pixels,boolean alpha){
        int width=pixels[0];
        for(int y=254;y<259;y++)for(int x=254;x<259;x++)
            pixels[2+y*width+x]=alpha?0x5be8179a:0xffe8179a;
    }
    private static void updateMeasured(SceneFrameDrawable scene,int[] pixels,int expectedWrites){
        scene.setDiagnosticsEnabled(true);
        scene.resetDiagnostics();
        scene.update(pixels);
        long[] counters=scene.diagnosticsSnapshot();
        require(counters[4]==expectedWrites,"Expected "+expectedWrites+" actual tile writes, got "+counters[4]);
        require((expectedWrites==0)==(counters[5]==0),"Tile upload bytes do not match actual writes");
    }
    private static void compare(Instrumentation test,SceneFrameDrawable scene,int[] pixels) {
        int width=pixels[0],height=pixels[1];
        Bitmap full=Bitmap.createBitmap(pixels,2,width,width,height,Bitmap.Config.ARGB_8888);
        require(Arrays.equals(read(full),read(scene.getBitmap())),"Full CPU frame differs");
        BitmapDrawable reference=new BitmapDrawable(test.getTargetContext().getResources(),full);
        for(int[] size:new int[][]{{width,height},{854,480},{1920,1080},{735,439},{1,1}})for(int alpha:new int[]{255,117}) {
            Bitmap expected=Bitmap.createBitmap(size[0]+14,size[1]+18,Bitmap.Config.ARGB_8888);
            Bitmap actual=Bitmap.createBitmap(expected.getWidth(),expected.getHeight(),Bitmap.Config.ARGB_8888);
            reference.setBounds(7,9,7+size[0],9+size[1]);scene.setBounds(reference.getBounds());
            reference.setFilterBitmap(true);scene.setFilterBitmap(true);
            reference.setAlpha(alpha);scene.setAlpha(alpha);
            reference.draw(new Canvas(expected));scene.draw(new Canvas(actual));
            int[] a=read(expected),b=read(actual);
            int mismatches=0,maxDelta=0;
            for(int i=0;i<a.length;i++) {
                require((a[i]>>>24)==(b[i]>>>24),"Scaled alpha differs");
                if(a[i]!=b[i])mismatches++;
                for(int shift=0;shift<24;shift+=8)maxDelta=Math.max(maxDelta,Math.abs(((a[i]>>>shift)&255)-((b[i]>>>shift)&255)));
            }
            android.util.Log.i("AdvHDTilesQA","source="+width+"x"+height+" target="+size[0]+"x"+size[1]+" alpha="+alpha+" mismatches="+mismatches+" max_channel_delta="+maxDelta);
            require(mismatches==0,"Software rendering differs");
            expected.recycle();actual.recycle();
        }
        full.recycle();
    }
    static void runGpu(Instrumentation test) {
        Bundle result=new Bundle();Activity activity=null;
        try {
            activity=test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            Activity target=activity;
            for(int[] source:new int[][]{{1280,720},{513,517}}) {
            int width=source[0],height=source[1];
            int[] pixels=new int[width*height+2];pixels[0]=width;pixels[1]=height;fill(pixels,0);
            SceneFrameDrawable scene=new SceneFrameDrawable(test.getTargetContext().getResources(),pixels);
            BitmapDrawable reference=new BitmapDrawable(test.getTargetContext().getResources(),Bitmap.createBitmap(pixels,2,width,width,height,Bitmap.Config.ARGB_8888));
            BitmapDrawable[] active={reference};
            View view=new View(target){@Override protected void onDraw(Canvas canvas){canvas.drawColor(0xff235785);active[0].draw(canvas);}};
            test.runOnMainSync(()->target.setContentView(view));test.waitForIdleSync();
            for(String stage:new String[]{"initial","halo-edit","unchanged","full-change","halo-after-full","translucent","alpha-halo","alpha-unchanged"}) {
            if(stage.equals("halo-edit")||stage.equals("halo-after-full"))halo(pixels,false);
            if(stage.equals("full-change"))fill(pixels,91);
            if(stage.equals("translucent"))translucent(pixels);
            if(stage.equals("alpha-halo"))halo(pixels,true);
            int tileWrites=stage.equals("halo-edit")||stage.equals("halo-after-full")||stage.equals("alpha-halo")?tileCount(width,height):0;
            test.runOnMainSync(()->updateMeasured(scene,pixels,tileWrites));
            reference=new BitmapDrawable(test.getTargetContext().getResources(),Bitmap.createBitmap(pixels,2,width,width,height,Bitmap.Config.ARGB_8888));
            final BitmapDrawable full=reference;
            for(int[] size:new int[][]{{width,height},{854,480},{1216,684},{1920,1080},{735,439},{1,1}})for(int alpha:new int[]{255,117}) {
                test.runOnMainSync(()->{full.setBounds(7,9,7+size[0],9+size[1]);scene.setBounds(full.getBounds());full.setFilterBitmap(true);scene.setFilterBitmap(true);full.setAlpha(alpha);scene.setAlpha(alpha);active[0]=full;view.invalidate();});
                Thread.sleep(100);Bitmap expected=copyWindow(target);
                test.runOnMainSync(()->{active[0]=scene;view.invalidate();});Thread.sleep(100);Bitmap actual=copyWindow(target);
                int[] a=read(expected),b=read(actual);int mismatches=0,max=0,boundaryMax=0;
                boolean[] borderX=new boolean[expected.getWidth()],borderY=new boolean[expected.getHeight()];
                for(int x=0;x<borderX.length;x++)for(int edge=256;edge<width;edge+=256)borderX[x]|=Math.abs(x-(7+edge*size[0]/(float)width))<=2;
                for(int y=0;y<borderY.length;y++)for(int edge=256;edge<height;edge+=256)borderY[y]|=Math.abs(y-(9+edge*size[1]/(float)height))<=2;
                for(int i=0;i<a.length;i++) {
                    if(a[i]!=b[i])mismatches++;
                    int x=i%expected.getWidth(),y=i/expected.getWidth();
                    boolean boundary=borderX[x]||borderY[y];
                    for(int shift=0;shift<32;shift+=8){int delta=Math.abs(((a[i]>>>shift)&255)-((b[i]>>>shift)&255));max=Math.max(max,delta);if(boundary)boundaryMax=Math.max(boundaryMax,delta);}
                }
                android.util.Log.i("AdvHDTilesQA","GPU source="+width+"x"+height+" target="+size[0]+"x"+size[1]+" stage="+stage+" alpha="+alpha+" mismatches="+mismatches+" max_channel_delta="+max+" boundary_max="+boundaryMax);
                require(max<=1,"Hardware tiled sampling differs by "+max);
                expected.recycle();actual.recycle();
            }
            }
            }
            result.putString("stream","Hardware texture sampling comparisons passed source/display sizes, partial halo/unchanged/full updates, translucent pixels and alpha values.\n");
        }catch(Throwable error){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally{if(activity!=null){Activity target=activity;test.runOnMainSync(target::finish);test.waitForIdleSync();}}
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static Bitmap copyWindow(Activity activity)throws Exception {
        View decor=activity.getWindow().getDecorView();Bitmap bitmap=Bitmap.createBitmap(decor.getWidth(),decor.getHeight(),Bitmap.Config.ARGB_8888);
        CountDownLatch done=new CountDownLatch(1);int[] status={-1};
        PixelCopy.request(activity.getWindow(),bitmap,value->{status[0]=value;done.countDown();},new Handler(Looper.getMainLooper()));
        require(done.await(5,TimeUnit.SECONDS)&&status[0]==PixelCopy.SUCCESS,"Window capture failed: "+status[0]);return bitmap;
    }
    private static int[] read(Bitmap bitmap) {
        int[] pixels=new int[bitmap.getWidth()*bitmap.getHeight()];bitmap.getPixels(pixels,0,bitmap.getWidth(),0,0,bitmap.getWidth(),bitmap.getHeight());return pixels;
    }
    private static void require(boolean ok,String message){if(!ok)throw new AssertionError(message);}
}
