# 第六章 文件系统与第七章管道

## 实现

`linkat` 增加一个指向同一 inode 的目录项。`unlinkat` 删除目录项，最后一个名字和最后一个打开引用都消失时回收 inode 和数据块。`fstat` 通过文件描述符返回 inode 编号、类型和当前链接数，支持结果跨页写回。

## 第六章问答

根 inode 保存根目录的数据块索引，目录项再将文件名映射到 inode 编号。打开文件时，easy-fs 通过它查找对应的 inode。根 inode 损坏可能导致目录不可读、文件名查找失败或访问错误的数据块，即使部分文件数据本身还在磁盘上。

## 第七章问答

1. `cat notes.txt | wc -l`。Shell 把 `cat` 的标准输出接到管道写端，把 `wc` 的标准输入接到读端。`cat` 关闭写端后，`wc` 读到 EOF，输出换行符数。
2. 多进程可以共用消息队列。发送时指定目标进程和消息，内核按目标入队并唤醒接收者。接收时按本进程取队列，空队列可以阻塞等待。内核还应限制队列容量和发送权限，并在进程退出时清理其消息。

[第六章](https://learningos.cn/rCore-Tutorial-Guide/chapter6/4exercise.html) · [第七章](https://learningos.cn/rCore-Tutorial-Guide/chapter7/3exercise.html)

## 荣誉准则与来源

LearningOS 教学框架与前章实现，Codex 协助适配进程调用、实现硬链接及整理报告。 参考各章实验指导，使用课程官方检查器验证。此报告及代码包含上述来源与工具协助。

[课程荣誉准则](https://learningos.cn/rCore-Tutorial-Guide/honorcode.html)
