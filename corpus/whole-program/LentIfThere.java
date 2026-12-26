import java.util.ArrayList;
import java.util.List;

public class LentIfThere {
    private final List<String> done = new ArrayList<>();
    private int turn;

    private String side(int n) {
        turn++;
        return n % 3 == 0 ? null : "side" + n + turn;
    }

    private void run(String action, int cause) {
        if (action == null) {
            done.add("nothing " + cause);
            return;
        }
        done.add(action + " by " + cause);
    }

    private void start(String action, List<String> before) {
        int cause = turn;
        List<String> kept = new ArrayList<>(before);
        kept.add("last");
        String name = "n" + kept.size();
        String shown = name;
        List<String> all = kept;
        if (cause == 4) {
            action = null;
            all = null;
            shown = null;
        }
        run(action, cause);
        runAll(all, cause);
        run(shown, -1);
        kept.add(name);
        done.add(name + kept.size());
    }

    private void runAll(List<String> all, int cause) {
        if (all == null) {
            done.add("no list " + cause);
            return;
        }
        done.add(all.size() + " by " + cause);
    }

    private void go(int n) {
        String side = side(n);
        if (side != null) {
            start(side, new ArrayList<>(done));
        }
        if (n > 3) {
            run(null, n);
            runAll(null, n);
        }
    }

    public static void main(String[] args) {
        LentIfThere all = new LentIfThere();
        for (int i = 0; i < 6; i++) {
            all.go(i);
        }
        System.out.println(all.done);
    }
}
