import java.util.ArrayList;
import java.util.List;

/** Tests for the class of an object that may be missing, and what the object is used for after them. */
public class KindsThatMayBeMissing {
    static abstract class Piece {
        int strength;
        Piece behind;

        Piece(int strength) {
            this.strength = strength;
        }
    }

    static class Wall extends Piece {
        int height;

        Wall(int strength, int height) {
            super(strength);
            this.height = height;
        }
    }

    static class Archer extends Piece {
        int arrows;
        Piece target;

        Archer(int strength, int arrows) {
            super(strength);
            this.arrows = arrows;
        }
    }

    static class Arrow extends Piece {
        Piece from;

        Arrow(Piece from) {
            super(1);
            this.from = from;
        }
    }

    static String told(Piece piece) {
        if (piece instanceof Archer) {
            return "an archer with " + ((Archer) piece).arrows + " arrows and strength " + piece.strength;
        }
        if (piece instanceof Arrow) {
            Piece from = ((Arrow) piece).from;
            return "an arrow of " + told(from);
        }
        return piece == null ? "nothing" : "a wall of strength " + piece.strength;
    }

    static int hit(Piece by, Piece on) {
        Piece source = null;
        if (by instanceof Archer || by instanceof Wall) {
            source = by;
        } else if (by instanceof Arrow) {
            source = ((Arrow) by).from;
        }
        int harm = 1;
        if (source instanceof Wall) {
            harm = source.strength / 10 + ((Wall) source).height;
        }
        if (source != null && source instanceof Archer archer && archer.target != on) {
            harm += archer.arrows;
        }
        on.strength -= harm;
        return harm;
    }

    static Piece at(List<Piece> pieces, int n) {
        return n < pieces.size() ? pieces.get(n) : null;
    }

    static int strongest(Piece first) {
        int most = 0;
        for (Piece at = first; at != null; at = at.behind) {
            Piece now = at;
            if (now.strength > most) {
                most = now.strength;
            }
        }
        return most;
    }

    public static void main(String[] args) {
        List<Piece> pieces = new ArrayList<>();
        Archer archer = new Archer(30, 4);
        Wall wall = new Wall(100, 3);
        Arrow arrow = new Arrow(archer);
        pieces.add(archer);
        pieces.add(wall);
        pieces.add(arrow);
        archer.target = wall;
        wall.behind = archer;
        archer.behind = arrow;
        archer.arrows--;
        wall.height += 2;
        for (int i = 0; i < 4; i++) {
            System.out.println(told(at(pieces, i)));
        }
        System.out.println(hit(archer, wall) + " " + hit(arrow, archer) + " " + hit(wall, archer) + " " + hit(null, archer));
        System.out.println(archer.strength + " " + wall.strength + " " + strongest(wall));
        Piece second = at(pieces, 1);
        if (!(second instanceof Wall)) {
            System.out.println("no wall");
            return;
        }
        System.out.println(second.strength + " " + second.behind.strength);
    }
}
