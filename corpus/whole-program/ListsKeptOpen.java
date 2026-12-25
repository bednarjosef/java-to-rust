import java.util.*;
public class ListsKeptOpen {
    static final class Context {
        final int id; final Map<Integer, List<Integer>> objects = new HashMap<>(); Context parent;
        Context(int id, Context parent) { this.id = id; this.parent = parent; }
        List<Integer> objectList(int key, boolean empty) {
            List<Integer> list = objects.computeIfAbsent(key, k -> new ArrayList<>());
            if (empty) list.clear();
            return list;
        }
    }
    static final class Host {
        final int id; int locks; Host rival; int[] heights = {1, 2, 3}; int[] floors = {0, 5, 0};
        Host(int id) { this.id = id; }
        boolean request(int candidate, int priority) { if ((candidate + locks) % 3 == 0) return false; locks += priority; if (rival != null) rival.locks++; return true; }
        List<Host> candidates(List<Host> all, int cone) { List<Host> out = new ArrayList<>(); for (Host h : all) if (h != this && (h.locks + cone) % 4 != 0) out.add(h); return out; }
        int fold() {
            int[] f = floors; int count = Math.min(heights.length, f.length); int total = 0;
            for (int i = 0; i < count; i++) { total += heights[i]; int floor = f[i]; if (floor > total) { total = floor; f[i] = 0; } }
            return total;
        }
    }
    static final Map<Host, List<int[]>> queues = new HashMap<>();
    static void mark(Host by, Host target, int priority, List<int[]> queue) {
        for (int[] entry : queue) if (entry[0] == target.id) { entry[1] = Math.max(entry[1], priority); return; }
        queue.add(new int[] {target.id, priority});
    }
    static int claim(Host host, Context context, List<Host> all, int key, boolean append) {
        List<Integer> claimed = context.objectList(key, !append);
        List<Host> pool = host.candidates(all, key);
        int n = 0;
        for (Host candidate : pool) if (host.request(candidate.id, key + 1)) { claimed.add(candidate.id); n++; }
        return n;
    }
    public static void main(String[] args) {
        List<Host> all = new ArrayList<>();
        for (int i = 0; i < 6; i++) { all.add(new Host(i)); if (i > 0) all.get(i).rival = all.get(i - 1); }
        Context root = new Context(0, null); Context[] each = { root, new Context(1, root), new Context(2, root) };
        List<int[]> queue = new ArrayList<>();
        for (int r = 0; r < 4; r++) for (Host h : all) {
            Context c = each[(h.id + r) % 3];
            int n = claim(h, c, all, r % 2, h.id % 2 == 0);
            mark(h, all.get((h.id * 2 + r) % 6), r, queue);
            System.out.println(h.id + " " + n + " " + c.objects.get(r % 2) + " " + h.locks + " " + h.fold() + " " + (c.parent == null ? -1 : c.parent.objects.size()));
        }
        for (int[] e : queue) System.out.print(e[0] + ":" + e[1] + " ");
        System.out.println();
    }
}
