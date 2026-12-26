/** Constants whose names Rust writes alike, one that is called as Rust calls the type itself, and constants that have names of their own. */
public class ConstantsWithNames {
    enum Release {
        JDK1_2("1.2"), JDK12("12"), JDK_17("17");
        final String name;
        Release(String name) { this.name = name; }
        boolean isOld() { return name.startsWith("1."); }
    }
    enum Unit {
        METER, SELF;
        String text(int n) { return n + " " + name().toLowerCase(); }
    }
    static Release of(String name) {
        for (Release r : Release.values()) if (r.name.equals(name)) return r;
        return Release.valueOf(name);
    }
    public static void main(String[] args) {
        for (Release r : Release.values()) System.out.println(r + " " + r.name + " " + r.isOld() + " " + r.name());
        System.out.println(of("12") + " " + of("JDK1_2").name);
        for (Unit u : Unit.values()) System.out.println(u.text(3) + " " + u);
    }
}
