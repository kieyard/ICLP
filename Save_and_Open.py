#imports necasery scripts
import os, sys
from tkinter import filedialog
from tkinter import *



#saves canvas data to file
def saveFile(File_Name, Layer_name, Layer_Data):
	global objList
	root = Tk()
	root.filename = filedialog.asksaveasfilename(initialdir="/", title="Select file", filetypes=(("txt files", "*.txt"), ("all files", "*.*")))

	fileSave = open(root.filename, "w")
	for line in objList:
		for value in line:
			fileSave.write(value + ",")
	fileSave.close()

	print(root.filename + " has been saved")

	'''
	dir_path = os.path.dirname(os.path.realpath(__file__))
	#print (dir_path)

	if not os.path.isdir(dir_path + "/files/" + File_Name):
		os.makedirs(dir_path + "/files/" + File_Name, True)

	File = open(dir_path + "/files/" + File_Name + "/" + Layer_name + ".txt","w")
	#print ("file open")
	File.write(str(Layer_Data))
	#print ("data added")
	File.close()
	#print("file closed")

	#with open("/files/" + File_Name + "/" + Layer_name + ".txt", 'w') as file_to_write:
	#	file_to_write.write(str(Layer_Data))
	'''

#loads file data to canvas 
def loadFile():
	global objList
	root = Tk()
	root.filename = filedialog.askopenfilename(initialdir="/", title="Select file", filetypes=(("txt files", "*.txt"), ("all files", "*.*")))
	fileOpenedName = root.filename
	print(fileOpenedName + " has been opened")

	curFile = open(fileOpenedName, "r")
	objList = []
	for line in curFile:
		objList.append(line.split(","))
	curFile.close()

	'''
	print("file loaded")
	Layer_Data = []
	dir_path = os.path.dirname(os.path.realpath(__file__))

	if not os.path.isdir(dir_path + "/files/" + File_Name):
		print("Error: File Doesn't Exist")

	File = open(dir_path + "/files/" + File_Name + "/" + Layer_name + ".txt","r")
	#print ("file open")
	for data in File:
		Layer_Data.append(data.split(","))
	print (Layer_Data)
	File.close()
	#print("file closed")'''