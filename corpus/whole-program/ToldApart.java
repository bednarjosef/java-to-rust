import java.util.ArrayList;
import java.util.List;

/** Methods of one name, and the same method of several kinds: what they are called where they are functions. */
public class ToldApart {
    interface Thing {
        void step(int by);

        int height();
    }

    static final class Tower implements Thing {
        private int floors = 3;

        @Override
        public void step(int by) {
            floors += by;
            board.log.add("tower of " + floors);
        }

        @Override
        public int height() {
            return floors * 3;
        }
    }

    static final class Ship implements Thing {
        private int deck;

        @Override
        public void step(int by) {
            deck -= by;
            board.log.add("ship at " + deck);
            if (deck < -4) {
                board.things.get(0).step(1);
            }
        }

        @Override
        public int height() {
            return deck;
        }
    }

    static final class Board {
        final List<Thing> things = new ArrayList<>();
        final List<String> log = new ArrayList<>();

        void draw(String what) {
            log.add(what);
        }

        void draw(String what, int x, int y) {
            log.add(what + " at " + x + "," + y);
        }

        void draw(String what, int offsetX, int offsetY, boolean turned) {
            log.add(what + " by " + offsetX + "," + offsetY + (turned ? " turned" : ""));
        }

        void mark(int x, int y) {
            log.add("mark " + x + "," + y);
        }

        void mark(int x, int y, int offsetLeft, int offsetTop) {
            mark(x + offsetLeft, y + offsetTop);
        }

        void mark(int x, int y, String color) {
            log.add("mark " + x + "," + y + " " + color);
        }
    }

    static Board board = new Board();

    public static void main(String[] args) {
        board.things.add(new Tower());
        board.things.add(new Ship());
        for (int i = 0; i < 3; i++) {
            for (Thing thing : board.things) {
                thing.step(i + 1);
            }
        }
        board.draw("a");
        board.draw("b", 1, 2);
        board.draw("c", 3, 4, true);
        board.mark(1, 1);
        board.mark(1, 1, 5, 6);
        board.mark(2, 2, "red");
        int sum = 0;
        for (Thing thing : board.things) {
            sum += thing.height();
        }
        board.log.forEach(System.out::println);
        System.out.println(sum);
    }
}
