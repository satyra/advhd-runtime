package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.drawable.BitmapDrawable;
import android.os.SystemClock;
import android.widget.ImageView;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.Arrays;
import java.util.Comparator;

/** Shared fixture and published-checkpoint operations for round98 animation scenarios. */
final class AnimationCheckpointTestSupport {
    interface Check{boolean ready();}
    static Activity launch(Instrumentation t){return t.startActivitySync(new Intent(t.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));}
    static File fixture(Instrumentation t,Activity a,String name,boolean cold,String opening,String calls)throws Exception {
        File dir=new File(t.getTargetContext().getFilesDir(),name);
        if(cold)require(dir.isDirectory(),"Cold fixture absent: "+name);
        else {require(!dir.exists(),"Fixture already exists: "+name);Files.createDirectory(dir.toPath());
            for(File f:((File)get(a,"gameRoot")).listFiles())if(f.isFile()&&!f.getName().startsWith(".")&&!f.getName().equals("AdvHD.cmv")&&!f.getName().equals("Rio.arc"))Files.createSymbolicLink(new File(dir,f.getName()).toPath(),f.toPath());
            Files.copy(new File(opening).toPath(),new File(dir,"AdvHD.cmv").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            Files.copy(new File(calls).toPath(),new File(dir,"Rio.arc").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
        }
        field("gameRoot").set(a,dir);return dir;
    }
    static void start(Instrumentation t,Activity a){t.runOnMainSync(()->invoke(a,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},null,"CO_01","",0));}
    static void load(Instrumentation t,Activity a,int slot){t.runOnMainSync(()->invoke(a,"loadCheckpoint",new Class<?>[]{int.class},slot));}
    static void clickText(Instrumentation t,Activity a)throws Exception{await(t,a,()->get(a,"textReveal")==null,30000);t.runOnMainSync(()->((TextView)get(a,"subtitle")).performClick());}
    static String journal(Activity a){return (String)get(a,"checkpointJournal");}
    static long waitId(Activity a){return ((Number)get(a,"waitId")).longValue();}
    static boolean ready(Activity a){return !Boolean.TRUE.equals(get(a,"restoringJournal"))&&!Boolean.TRUE.equals(get(a,"callbackCheckpointBlocked"))&&get(a,"waitId")!=null&&get(a,"checkpointImage")!=null&&!journal(a).isEmpty();}
    static String identity(Activity a,String kind){return kind.equals("W:false")?"W:"+waitId(a)+":false":kind+":"+get(a,"currentScript")+":"+get(a,"currentPc")+":"+waitId(a);}
    static void exact(Activity a,String kind,String version){CheckpointJournalAssertions.boundary(journal(a),version,identity(a,kind));}
    static void save(Instrumentation t,Activity a,SharedPreferences saves,File dir,int slot,String kind,String version)throws Exception {
        exact(a,kind,version);t.runOnMainSync(()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},slot));
        require(saves.getInt("slot_"+slot+"_pc",-1)==(Integer)get(a,"currentPc"),"Save PC differs slot"+slot);
        require(saves.getString("slot_"+slot+"_journal","").equals(journal(a)),"Persisted journal differs slot"+slot);
        Files.write(new File(dir,"slot-"+slot+".hash").toPath(),Integer.toString(hash((Bitmap)get(a,"checkpointImage"))).getBytes(java.nio.charset.StandardCharsets.UTF_8));thumbnail(a,saves,slot);
    }
    static void checkSaved(Activity a,SharedPreferences saves,File dir,int slot)throws Exception {
        int expected=Integer.parseInt(new String(Files.readAllBytes(new File(dir,"slot-"+slot+".hash").toPath()),java.nio.charset.StandardCharsets.UTF_8));
        require(hash((Bitmap)get(a,"checkpointImage"))==expected,"Frozen restored full frame differs slot"+slot);thumbnail(a,saves,slot);
    }
    static void checkRestored(Activity a,SharedPreferences saves,File dir,int slot)throws Exception {
        checkSaved(a,saves,dir,slot);require(journal(a).equals(saves.getString("slot_"+slot+"_journal","")),"Restored published journal differs slot"+slot);
    }
    static void thumbnail(Activity a,SharedPreferences saves,int slot){Bitmap scaled=Bitmap.createScaledBitmap((Bitmap)get(a,"checkpointImage"),160,90,true);ByteArrayOutputStream out=new ByteArrayOutputStream();require(scaled.compress(Bitmap.CompressFormat.JPEG,80,out),"JPEG compression failed");scaled.recycle();require(android.util.Base64.encodeToString(out.toByteArray(),android.util.Base64.NO_WRAP).equals(saves.getString("slot_"+slot+"_thumbnail",null)),"Frozen JPEG differs slot"+slot);}
    static Bitmap live(Activity a){return ((BitmapDrawable)((ImageView)get(a,"background")).getDrawable()).getBitmap();}
    static int hash(Bitmap b){int[] pixels=new int[b.getWidth()*b.getHeight()];b.getPixels(pixels,0,b.getWidth(),0,0,b.getWidth(),b.getHeight());return Arrays.hashCode(pixels);}
    static int roiHash(Bitmap b,int[] r){int[] pixels=new int[r[2]*r[3]];b.getPixels(pixels,0,r[2],r[0],r[1],r[2],r[3]);return Arrays.hashCode(pixels);}
    static boolean roiVisible(Bitmap b,int[] r){int[] pixels=new int[r[2]*r[3]];b.getPixels(pixels,0,r[2],r[0],r[1],r[2],r[3]);for(int color:pixels)if((color&0x00ffffff)!=0)return true;return false;}
    static int[] roi(String encoded){String[] parts=encoded.split(",");require(parts.length==4,"Expected x,y,width,height ROI");return Arrays.stream(parts).mapToInt(Integer::parseInt).toArray();}
    static String text(Activity a,String field){return ((TextView)get(a,field)).getText().toString();}
    static void await(Instrumentation t,Activity a,Check c,long timeout)throws Exception {long end=SystemClock.uptimeMillis()+timeout;boolean[] ok={false};do{t.runOnMainSync(()->ok[0]=c.ready());if(ok[0])return;String status=text(a,"status");require(!status.contains("Probe failed"),status);Thread.sleep(25);}while(SystemClock.uptimeMillis()<end);throw new AssertionError("Animation scenario timed out pc="+get(a,"currentPc")+" status="+text(a,"status"));}
    static void finish(Instrumentation t,Activity a){t.runOnMainSync(()->{invoke(a,"clearOpening",new Class<?>[0]);a.finish();});t.waitForIdleSync();}
    static void remove(File f)throws java.io.IOException{if(f!=null&&f.exists())try(java.util.stream.Stream<java.nio.file.Path> paths=Files.walk(f.toPath())){for(java.nio.file.Path p:(Iterable<java.nio.file.Path>)paths.sorted(Comparator.reverseOrder())::iterator)Files.delete(p);}}
    static Field field(String n)throws ReflectiveOperationException{Field f=MainActivity.class.getDeclaredField(n);f.setAccessible(true);return f;}
    static Object get(Activity a,String n){try{return field(n).get(a);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    static Object invoke(Activity a,String n,Class<?>[] types,Object...args){try{Method m=MainActivity.class.getDeclaredMethod(n,types);m.setAccessible(true);return m.invoke(a,args);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    static void require(boolean ok,String message){if(!ok)throw new AssertionError(message);}
}
