import java.util.ArrayList;
import java.util.List;

/** Loops over an object's list whose bodies pass the object on. */
public class OutOfField {
    static class Shot {
        int left;

        Shot(int left) {
            this.left = left;
        }

        void tick(Arena arena) {
            left--;
            arena.score += left;
            arena.log.add("shot " + left);
        }

        void split(Arena arena) {
            if (left > 2) {
                arena.fire(left - 2);
            }
        }
    }

    static class Report {
        final int count;

        Report(Arena arena) {
            count = arena.shots.size();
        }
    }

    static class Long extends Report {
        final String text;

        Long(Arena arena, String text) {
            super(arena);
            this.text = text;
        }
    }

    static class Arena {
        final List<Shot> shots = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        int score;

        void fire(int left) {
            shots.add(new Shot(left));
        }

        void tick() {
            for (Shot shot : shots) {
                shot.tick(this);
            }
            shots.removeIf(s -> s.left <= 0);
        }

        void report() {
            for (Shot shot : shots) {
                shot.left += 10;
                Long report = new Long(this, "there are ");
                System.out.println(report.text + report.count + " " + shot.left);
            }
        }

        boolean any(int left) {
            for (Shot shot : shots) {
                shot.tick(this);
                if (shot.left == left) {
                    return true;
                }
            }
            return false;
        }

        void count() {
            for (Shot shot : shots) {
                shot.left += size();
            }
        }

        int size() {
            return shots.size();
        }
    }

    public static void main(String[] args) {
        Arena arena = new Arena();
        for (int i = 1; i <= 5; i++) {
            arena.fire(i);
        }
        for (int i = 0; i < 2; i++) {
            arena.tick();
            System.out.println(arena.shots.size() + " " + arena.score);
        }
        arena.report();
        arena.count();
        System.out.println(arena.any(13) + " " + arena.size() + " " + arena.score);
        for (Shot shot : new ArrayList<>(arena.shots)) {
            shot.split(arena);
        }
        System.out.println(arena.size() + " " + arena.log.size() + " " + arena.log.get(arena.log.size() - 1));
    }
}
