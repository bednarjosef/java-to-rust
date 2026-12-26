import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** A program with many variables, some of which take a call to get their first values. */
public class ManyVariables {
    static int width = 3, height = 4, turn, score, lives = 3, level = 1, seed = 17;
    static String title = "game";
    static boolean paused, over;
    static final List<String> log = new ArrayList<>();
    static final Map<String, Integer> best = new HashMap<>();
    static int x = id("x"), y = id("y");
    static final int area = area(2);

    static int id(String name) {
        best.put(name, best.size());
        return best.size();
    }

    static int area(int n) {
        return width * height * n;
    }

    static void step(int by) {
        turn++;
        score += by * level + next() % 5;
        if (score > 20) {
            level++;
            lives--;
        }
        if (turn % 3 == 0) {
            paused = !paused;
        }
        over = lives == 0;
        log.add(title + turn + (paused ? "p" : ""));
        width += turn % 2;
        height -= turn % 2;
        title = title.length() > 6 ? "g" : title + "x";
    }

    static int next() {
        seed = seed * 31 % 101;
        return seed;
    }

    public static void main(String[] args) {
        for (int i = 0; i < 9 && !over; i++) {
            step(i);
        }
        System.out.println(log + " " + score + " " + level + " " + lives);
        System.out.println(area + " " + area(1) + " " + (x + y) + " " + best.get("y"));
    }
}
