// The old value of the target of `+=` is read before its right side runs, which can change it.
public class CompoundOrder {
    int total = 1;
    int[] memory = new int[4];
    int sp = 2;
    static int count = 5;

    int next() {
        total *= 10;
        return total;
    }

    int pop() {
        memory[sp] = 7;
        sp--;
        return sp;
    }

    static int bump() {
        count += 100;
        return 1;
    }

    public static void main(String[] args) {
        CompoundOrder c = new CompoundOrder();
        c.total += c.next();
        System.out.println(c.total);
        c.memory[c.sp] += c.pop();
        System.out.println(c.memory[2] + " " + c.memory[1] + " " + c.sp);
        count += bump();
        System.out.println(count);
        int x = 3;
        x += x++ * 2;
        System.out.println(x);
        int i = 1;
        c.memory[i] = i = 3;
        System.out.println(c.memory[1] + " " + c.memory[3] + " " + i);
    }
}
