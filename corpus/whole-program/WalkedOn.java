import java.util.Arrays;
import java.util.Iterator;
import java.util.List;

public class WalkedOn {
    static int widest(List<Integer> sizes) {
        Iterator<Integer> all = sizes.iterator();
        int best = all.next();
        while (all.hasNext()) {
            int e = all.next();
            System.out.println("then " + e);
            if (e > best) {
                best = e;
            }
        }
        return best;
    }

    static String text(List<String> parts) {
        Iterator<String> it = parts.iterator();
        StringBuilder out = new StringBuilder();
        if (it.hasNext()) {
            out.append("first ").append(it.next());
        }
        while (it.hasNext()) {
            String s = it.next();
            out.append(", ").append(s);
        }
        return out.toString();
    }

    public static void main(String[] args) {
        System.out.println(widest(Arrays.asList(3, 4, 1)));
        System.out.println(text(Arrays.asList("a", "b", "c")) + text(List.of()));
    }
}
