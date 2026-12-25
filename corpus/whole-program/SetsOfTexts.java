import java.util.*;
public class SetsOfTexts {
    static final Set<String> KNOWN = Set.of("Damage", "Radius", "Effect", "x");
    static final Set<String> FLAGS = Set.of("Hidden", "Shown");
    static final class Kind {
        final List<String> fields = new ArrayList<>();
        final Set<String> flags = new TreeSet<>();
        Kind(String line) {
            for (String part : line.split(",")) {
                if (part.startsWith("+")) flags.add(part.substring(1)); else fields.add(part);
            }
        }
        boolean fits() {
            return fields.stream().allMatch(it -> Set.of("Damage", "Radius", "Effect").contains(it))
                && flags.stream().allMatch(it -> Set.of("Hidden").contains(it));
        }
        boolean named() {
            return KNOWN.containsAll(fields) || fields.stream().noneMatch(KNOWN::contains) && FLAGS.containsAll(flags);
        }
        boolean odd(Set<String> known) {
            for (String f : fields) if (!known.contains(f) && !List.of("x", "y").contains(f)) return true;
            return false;
        }
    }
    static boolean valid(String key, Object value) {
        return List.of("Amount", "Speed").contains(key) ? value instanceof Integer : key.equals("Scaling");
    }
    public static void main(String[] args) {
        for (String line : List.of("Damage,Radius,+Hidden", "Damage,Speed", "Effect,+Shown", "x,y")) {
            Kind k = new Kind(line + (args.length > 3 ? "z" : ""));
            System.out.println(k.named() + " " + k.fits() + " " + k.odd(Set.of("Damage", "Radius")) + " " + k.fields.size());
            for (String f : k.fields) System.out.println(f + valid(f, k.flags.size()));
        }
    }
}
