/* _start: call work(s1) s2 times, then jump to the exit address in s3. */
    .section .text.start
    .globl _start
_start:
1:  mv a0, s1
    call work
    sd a0, 0(s4)
    addi s2, s2, -1
    bnez s2, 1b
    jr s3
