# 第五章 进程管理与 Stride

## 实现

`spawn` 从内置 ELF 创建子进程，登记父子关系并加入就绪队列。Stride 为进程设置默认优先级 16，选中进程后按优先级累加步长。新进程从当前调度位置起步，`yield` 或时间片用完时保留累计值。地址空间继承第四章的匿名映射，`fork` 为子进程复制匿名页。

## 问答

1. 若直接比较 8 位无符号整数，P2 从 250 加 10 后变成 4。由于 4 小于 255，调度器会错误地再次选择 P2。用真实累计量看，P2 已到 260，应先运行 P1。
2. 每轮只增加当前最小的累计量。优先级至少为 2，因此单次增量最多是 `BigStride / 2`。选中的进程若形成新最大值，它比旧最小值最多多一个步长。其他情况下差值只会维持或缩小。
3. 用半环比较，并将顺序反转让最大堆弹出最早的累计值。若 `other.0.wrapping_sub(self.0)` 落在 `1..(1 << 63)`，则 `self` 对应更早的累计值，返回 `Some(Ordering::Greater)`。另一方向返回 `Less`，相等时返回 `Equal`。比较的前提是活跃累计值之间的真实距离小于半圈。

[实验题目](https://learningos.cn/rCore-Tutorial-Guide/chapter5/4exercise.html)

## 荣誉准则与来源

LearningOS 教学框架和 UTcore 中已有的内存管理、spawn 与 Stride 实现，Codex 协助移植、测试和整理报告。 参考各章实验指导，使用课程官方检查器验证。此报告及代码包含上述来源与工具协助。

[课程荣誉准则](https://learningos.cn/rCore-Tutorial-Guide/honorcode.html)
