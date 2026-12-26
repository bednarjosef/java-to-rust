import java.io.*;
import java.util.*;

/** What is closed, tested and asked for its text without anything coming of it. */
public class ClosedForNothing {
    static final class Printer implements Closeable {
        private final Appendable out;
        private String trailer;
        private int lines;
        Printer(Appendable out) { this.out = out; }
        void print(String s) throws IOException { out.append(s).append('\n'); lines++; }
        @Override public void close() throws IOException { close(false); }
        void close(boolean flush) throws IOException {
            if (flush) {
                if (out instanceof Flushable) {
                    ((Flushable) out).flush();
                }
            }
            if (out instanceof Closeable) {
                ((Closeable) out).close();
            }
        }
        void note(StringBuilder notes, String n) {
            if (n.length() > 2) {
                notes.append(n);
            } else if (notes != null) {
                trailer = notes.toString();
            }
            Objects.requireNonNull(n);
        }
        int lines() { return lines; }
    }

    static void write(String name) throws IOException {
        StringBuilder out = new StringBuilder();
        StringBuilder notes = new StringBuilder("n");
        try (Printer p = new Printer(out)) {
            p.print(name);
            p.note(notes, name);
            p.print("end");
            System.out.println(p.lines());
        }
        System.out.println("--- " + name + notes);
        System.out.println(out.toString().replace("\n", "\\n"));
    }

    public static void main(String[] args) throws IOException {
        write("one");
        write("tw");
        StringBuilder all = new StringBuilder();
        Printer p = new Printer(all);
        p.print("x");
        p.close();
        System.out.println(all);
    }
}
