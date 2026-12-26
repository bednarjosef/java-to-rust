import java.util.*;

public class NodesThatMove {
    static class Yard {
        final String name;
        final List<Cart> carts = new ArrayList<>();
        int moves;
        Yard(String name) { this.name = name; }
        void takeFrom(Yard other) {
            Cart c = other.carts.remove(0);
            c.yard = this;
            carts.add(c);
            moves++;
        }
    }
    static class Cart {
        Yard yard;
        final int load;
        Cart(Yard yard, int load) { this.yard = yard; this.load = load; }
        String where() { return load + " in " + yard.name + " after " + yard.moves; }
    }
    public static void main(String[] args) {
        Yard north = new Yard("north");
        Yard south = new Yard("south");
        for (int i = 0; i < 3; i++) north.carts.add(new Cart(north, i));
        Cart first = north.carts.get(0);
        south.takeFrom(north);
        System.out.println(first.where());
        for (Cart c : north.carts) System.out.println(c.where());
        north.takeFrom(south);
        System.out.println(first.where());
    }
}
