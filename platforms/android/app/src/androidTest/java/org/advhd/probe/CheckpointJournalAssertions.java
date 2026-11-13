package org.advhd.probe;

/** Assertions against the versioned, run-compressed journal wire contract. */
final class CheckpointJournalAssertions {
    static void boundary(String encoded,String version,String identity) {
        require(encoded.startsWith(version+";"),"Expected "+version+" journal, got "+encoded.substring(0,Math.min(2,encoded.length())));
        String run=encoded.substring(encoded.lastIndexOf(';')+1);int comma=run.indexOf(',');
        require(comma>0&&Integer.parseInt(run.substring(0,comma))==1,"Published boundary is not a single final journal run");
        String last=run.substring(run.lastIndexOf('|')+1);
        if(last.indexOf(',')>=0)last=last.substring(last.indexOf(',')+1);
        require(last.equals(identity+"="),"Final journal boundary differs: expected "+identity+" got "+last);
    }
    static int decisionCount(String encoded,String identity,String value) {
        int result=0;String[] runs=encoded.split(";");
        for(int i=1;i<runs.length;i++) {int comma=runs[i].indexOf(',');int count=Integer.parseInt(runs[i].substring(0,comma));
            for(String token:runs[i].substring(comma+1).split("\\|"))if(token.equals(identity+"="+value))result+=count;
        }
        return result;
    }
    static int trueFamilyCount(String encoded,String family) {
        int result=0;String[] runs=encoded.split(";");
        for(int i=1;i<runs.length;i++) {int comma=runs[i].indexOf(',');int count=Integer.parseInt(runs[i].substring(0,comma));
            for(String token:runs[i].substring(comma+1).split("\\|"))if(token.startsWith(family+":")&&token.endsWith("=true"))result+=count;
        }
        return result;
    }
    private static void require(boolean ok,String message){if(!ok)throw new AssertionError(message);}
}
