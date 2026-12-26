import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** What may be missing is looked for in a container before it is added. */
public class AddedUnlessThere {
    private final Set<String> seen = new LinkedHashSet<>();
    private final Map<String, Integer> sizes = new HashMap<>();
    private final List<String> order = new ArrayList<>();
    private boolean expand;

    void addFile(String file) {
        if (file == null || seen.contains(file)) {
            return;
        }
        seen.add(file);
        if (expand) {
            seen.add(file + "/classes");
        }
    }

    int size(String file, int size) {
        if (file == null || sizes.containsKey(file) || file.length() > 3) {
            return -1;
        }
        sizes.put(file, size);
        order.add(file + ":" + size);
        return size;
    }

    public static void main(String[] args) {
        AddedUnlessThere all = new AddedUnlessThere();
        for (String s : "a::b:a".split(":")) {
            all.addFile(s.isEmpty() ? null : s);
        }
        all.expand = true;
        all.addFile("c");
        all.addFile(null);
        System.out.println(all.seen);
        String[] files = {"x", null, "xy", "x", "xyzw"};
        for (int i = 0; i < files.length; i++) {
            System.out.print(all.size(files[i], i) + " ");
        }
        System.out.println(all.order);
    }
}
