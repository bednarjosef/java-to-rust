import java.util.*;

public class BitSetsAndTokens {
    static List<Integer> primes(int below) {
        BitSet no = new BitSet(below);
        List<Integer> out = new ArrayList<>();
        for (int i = no.nextClearBit(2); i < below; i = no.nextClearBit(i + 1)) {
            out.add(i);
            for (int j = i * 2; j < below; j += i) {
                no.set(j);
            }
        }
        return out;
    }

    public static void main(String[] args) {
        System.out.println(primes(60));
        BitSet a = new BitSet();
        a.set(3);
        a.set(64);
        a.set(200, 204);
        a.clear(201);
        BitSet b = new BitSet(10);
        b.set(3);
        b.flip(202);
        System.out.println(a + " " + b + " " + a.cardinality() + " " + a.length() + " " + a.intersects(b));
        BitSet c = new BitSet();
        c.or(a);
        c.and(b);
        System.out.println(c + " " + c.equals(b) + " " + (c.hashCode() == b.hashCode()) + " " + c.hashCode() + " " + a.hashCode());
        a.andNot(b);
        a.xor(b);
        System.out.println(a + " " + a.get(1000) + " " + a.isEmpty() + " " + a.nextSetBit(65));
        try {
            a.set(-1);
        } catch (IndexOutOfBoundsException e) {
            System.out.println(e.getMessage());
        }
        StringTokenizer t = new StringTokenizer("a+b-(c)", "+-()", true);
        System.out.print(t.countTokens());
        while (t.hasMoreTokens()) {
            System.out.print(" " + t.nextToken());
        }
        System.out.println();
    }
}
