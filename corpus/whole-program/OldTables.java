import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.Hashtable;
import java.util.List;
import java.util.Map;
import java.util.Vector;
import java.util.WeakHashMap;

/** A register of rooms as programs kept it before there were other collections. */
public class OldTables {
    private final Hashtable<String, Integer> rooms = new Hashtable<>();
    private final Vector<String> order = new Vector<>();
    private final Map<String, String> notes = new WeakHashMap<>();

    void add(String name, int seats) {
        if (!rooms.containsKey(name)) {
            order.addElement(name);
        }
        rooms.put(name, seats);
    }

    int seats() {
        int sum = 0;
        for (Enumeration<Integer> each = rooms.elements(); each.hasMoreElements();) {
            sum += each.nextElement();
        }
        return sum;
    }

    List<String> names() {
        List<String> all = new ArrayList<>();
        Enumeration<String> keys = rooms.keys();
        while (keys.hasMoreElements()) {
            all.add(keys.nextElement());
        }
        Collections.sort(all);
        return all;
    }

    String line() {
        StringBuilder out = new StringBuilder();
        Enumeration<String> each = order.elements();
        while (each.hasMoreElements()) {
            out.append(each.nextElement());
            if (each.hasMoreElements()) {
                out.append(", ");
            }
        }
        return out.toString();
    }

    String note(String name) {
        return notes.computeIfAbsent(name, n -> n + " has " + rooms.get(n));
    }

    public static void main(String[] args) {
        OldTables it = new OldTables();
        it.add("red", 12);
        it.add("blue", 30);
        it.add("green", 7);
        it.add("red", 14);
        System.out.println(it.line() + " " + it.names() + " " + it.seats());
        System.out.println(it.rooms.contains(30) + " " + it.rooms.contains(12) + " " + it.order.elementAt(1));
        it.order.removeElement("blue");
        it.order.insertElementAt("grey", 1);
        it.order.setElementAt("pink", 0);
        System.out.println(it.line() + " " + it.note("blue") + " " + it.note("blue").length() + " " + it.notes.size());
        for (Enumeration<String> each = Collections.enumeration(it.names()); each.hasMoreElements();) {
            System.out.print(each.nextElement().charAt(0));
        }
        System.out.println();
    }
}
