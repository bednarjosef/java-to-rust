import java.util.*;

public class ComparedRows {
    record Ability(String name, int cost, List<String> unknown) {
        Ability { unknown = unknown == null ? List.of() : List.copyOf(unknown); }
        Ability with(int cost) { return new Ability(name, cost, unknown); }
    }
    static final class Row { final Ability ability; final int id; Row(int id, Ability ability) { this.id = id; this.ability = ability; } }
    static final class Holder { Row row; Holder next; int swaps; Holder(Row row) { this.row = row; } }

    static final Map<String, Ability> ABILITIES = new LinkedHashMap<>();

    static Ability parse(String line) {
        String[] parts = line.split(";");
        List<String> unknown = new ArrayList<>();
        for (int i = 2; i < parts.length; i++) { unknown.add(parts[i]); }
        return new Ability(parts[0], Integer.parseInt(parts[1]), unknown);
    }

    static String change(Holder h, Row next) {
        String refused = null;
        if (h.row.id == next.id) { refused = "the same row"; }
        else if (!Objects.equals(h.row.ability, next.ability)) { refused = "another ability"; }
        if (refused == null) { h.row = next; h.swaps++; if (h.next != null) { h.next.swaps++; } }
        return refused == null ? "done" : refused;
    }

    public static void main(String[] args) {
        for (String line : new String[] {"dash;3;a;b", "leap;4", "hook;5;c"}) { Ability a = parse(line); ABILITIES.put(a.name(), a); }
        Row a = new Row(1, ABILITIES.get("dash")), b = new Row(2, parse("dash;3;a;b")), c = new Row(3, a.ability.with(4)), d = new Row(4, null);
        Holder x = new Holder(a), y = new Holder(c);
        x.next = y; y.next = x;
        System.out.println(change(x, a) + ", " + change(x, b) + ", " + change(x, c) + ", " + change(y, d) + ", " + change(y, new Row(5, a.ability.with(3).with(4))));
        System.out.println(x.swaps + " " + y.swaps + " " + x.row.ability.unknown() + " " + y.row.ability);
        for (Ability it : ABILITIES.values()) { if (!it.unknown().isEmpty()) { System.out.println(it.name() + " " + String.join("+", it.unknown())); } }
    }
}
