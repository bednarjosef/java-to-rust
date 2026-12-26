/** Objects that are chosen first and tested then. */
public class ChosenThenTested {
    record Unit(String name, Unit parent, int hits) {}
    static String ownerOf(Unit u, boolean near) {
        Unit owner = u != null && near ? u.parent() : null;
        return owner == null ? "-" : owner.name();
    }
    static int power(Unit u, int n) {
        Unit from = n > 3 ? u.parent() : u;
        if (from == null) return 0;
        return from.hits() * n;
    }
    static int turns(Unit[] units) {
        int n = 0;
        for (int i = 0; i < units.length && n < 50; i += n % 2 + 1) {
            Unit u = units[i];
            if (u.hits() > 3) {
                n += u.hits();
                continue;
            }
            if (u.parent() == null) {
                n++;
                continue;
            } else {
                n += 2;
                continue;
            }
        }
        return n;
    }

    static String shown(Unit u, int n) {
        String s = n > 1 ? u.name() + "s" : null;
        if (s != null) System.out.println("many " + s);
        return s == null ? u.name() : s + n;
    }
    public static void main(String[] args) {
        Unit a = new Unit("a", null, 3), b = new Unit("b", a, 4);
        System.out.println(ownerOf(a, true) + ownerOf(b, true) + ownerOf(b, false) + ownerOf(null, true));
        System.out.println(turns(new Unit[] {a, b, a, a, b}));
        System.out.println(power(a, 1) + " " + power(a, 4) + " " + power(b, 4) + " " + shown(a, 1) + shown(b, 2));
    }
}
