import java.util.*;
import java.util.function.*;
public class BuildersInSeveralPlaces {
    static class Printer {
        final StringBuilder out;
        final String name;
        Printer(String name, StringBuilder out) { this.name = name; this.out = out; }
        void print(String s) { out.append(name).append(": ").append(s).append('\n'); }
        int size() { return out.length(); }
    }
    interface Listener { void heard(String s); }
    static class Bus {
        final List<Listener> all = new ArrayList<>();
        void add(Listener l) { all.add(l); }
        void say(String s) { for (Listener l : all) l.heard(s); }
    }
    static StringBuilder start(String s) { return new StringBuilder(s).append('>'); }
    public static void main(String[] args) {
        StringBuilder log = new StringBuilder();
        Bus bus = new Bus();
        bus.add(s -> log.append(s).append(';'));
        bus.add(s -> log.append(s.length()).append(' '));
        bus.say("one");
        bus.say("three");
        System.out.println(log + " " + log.length());
        StringBuilder shared = start("log");
        Printer a = new Printer("a", shared), b = new Printer("b", shared);
        a.print("hello");
        b.print("there");
        a.print("" + b.size());
        System.out.print(shared);
        shared.setLength(3);
        b.print("again" + shared.charAt(0));
        System.out.println(a.out.toString().trim() + (a.out == b.out) + a.out.indexOf("b"));
        shared.insert(0, "<").reverse();
        System.out.println(shared);
        StringBuilder none = args.length > 5 ? shared : null;
        System.out.println(none == null);
    }
}
